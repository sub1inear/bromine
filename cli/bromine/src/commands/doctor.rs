/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::path::Path;

use anyhow::{Result, bail};
use bromine_project::Project;
use bromine_project::project::DEFAULT_TARGET;
use bromine_serial::ports::{self, Port, PortKind};
use bromine_toolchain::COMPONENTS;
use serde::Serialize;

use crate::cli::DoctorArgs;
use crate::conductor::Conductor;
use crate::locations::Locations;
use crate::make::{COMPILER, MAKE, Toolchain};
use crate::output::{Output, table};
use crate::shim::{self, Installed};

const DOCTOR_KIND: &str = "doctor";
const MAKEFILE: &str = "Makefile";
const COMPILER_VERSION_FLAG: &str = "-dumpversion";
const MAKE_VERSION_FLAG: &str = "--version";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Status {
    Ok,
    Skipped,
    Warning,
    Error,
}

impl Status {
    fn label(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Skipped => "skipped",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

#[derive(Serialize)]
struct Check {
    name: String,
    status: Status,
    detail: String,
}

#[derive(Default)]
struct Checks(Vec<Check>);

impl Checks {
    fn add(&mut self, name: impl Into<String>, status: Status, detail: impl Into<String>) {
        self.0.push(Check {
            name: name.into(),
            status,
            detail: detail.into(),
        });
    }
}

pub fn doctor(args: DoctorArgs, out: &Output) -> Result<()> {
    let mut checks = Checks::default();
    bromine(&mut checks);
    toolchain(&mut checks);
    project(&mut checks, &args.project.project);
    devices(&mut checks);
    depots(&mut checks, out);
    pros_command(&mut checks);

    let checks = checks.0;
    out.result(DOCTOR_KIND, &checks, || {
        let rows: Vec<Vec<String>> = checks
            .iter()
            .map(|check| {
                vec![
                    check.name.clone(),
                    check.status.label().to_owned(),
                    check.detail.clone(),
                ]
            })
            .collect();
        table(&["Check", "Status", "Detail"], &rows)
    });
    let failed = checks.iter().filter(|c| c.status == Status::Error).count();
    if failed > 0 {
        bail!("{failed} of {} checks failed", checks.len());
    }
    Ok(())
}

fn bromine(checks: &mut Checks) {
    let location = match shim::executable() {
        Ok(exe) => format!(" at {}", exe.display()),
        Err(_) => String::new(),
    };
    checks.add(
        "Bromine",
        Status::Ok,
        format!("{}{location}", env!("CARGO_PKG_VERSION")),
    );
}

fn toolchain(checks: &mut Checks) {
    let toolchain = Toolchain::resolve();
    if matches!(&toolchain, Ok(toolchain) if toolchain.system) {
        checks.add("Toolchain", Status::Ok, "from PATH (system toolchain)");
    } else if COMPONENTS.is_empty() {
        checks.add(
            "Toolchain",
            Status::Error,
            "no toolchain is pinned for this platform",
        );
    } else {
        match Locations::new() {
            Ok(locations) => {
                let toolchains = locations.toolchains();
                for component in COMPONENTS {
                    let name = format!("{} {}", component.name, component.version);
                    match toolchains.is_installed(component) {
                        true => checks.add(
                            name,
                            Status::Ok,
                            toolchains.location(component).display().to_string(),
                        ),
                        false => checks.add(
                            name,
                            Status::Error,
                            "not installed; run `bromine toolchain install`",
                        ),
                    }
                }
            }
            Err(error) => checks.add("Toolchain", Status::Error, format!("{error:#}")),
        }
    }
    let Ok(toolchain) = toolchain else {
        return;
    };
    let make = match toolchain.make.is_absolute() {
        true => Some(toolchain.make.clone()),
        false => toolchain.find(MAKE),
    };
    tool(
        checks,
        &toolchain,
        "Compiler",
        COMPILER,
        toolchain.find(COMPILER).as_deref(),
        COMPILER_VERSION_FLAG,
    );
    tool(
        checks,
        &toolchain,
        "Make",
        MAKE,
        make.as_deref(),
        MAKE_VERSION_FLAG,
    );
}

fn tool(
    checks: &mut Checks,
    toolchain: &Toolchain,
    name: &str,
    program: &str,
    path: Option<&Path>,
    version_flag: &str,
) {
    let Some(path) = path else {
        checks.add(name, Status::Error, format!("`{program}` is not on PATH"));
        return;
    };
    let output = toolchain.command(path).arg(version_flag).output();
    match output {
        Ok(output) if output.status.success() => {
            let text = String::from_utf8_lossy(&output.stdout);
            let version = text.lines().next().unwrap_or_default().trim();
            checks.add(name, Status::Ok, format!("{version} at {}", path.display()));
        }
        Ok(output) => checks.add(
            name,
            Status::Error,
            format!("`{} {version_flag}` {}", path.display(), output.status),
        ),
        Err(error) => checks.add(
            name,
            Status::Error,
            format!("could not run {}: {error}", path.display()),
        ),
    }
}

fn project(checks: &mut Checks, start: &Path) {
    const NAME: &str = "Project";
    let Some(file) = Project::find(start) else {
        checks.add(
            NAME,
            Status::Skipped,
            format!("{} is not inside a project", start.display()),
        );
        return;
    };
    let project = match Project::load(&file) {
        Ok(project) => project,
        Err(error) => {
            checks.add(NAME, Status::Error, format!("{error:#}"));
            return;
        }
    };
    let summary = format!(
        "{} at {}, target {}",
        project.name(),
        project.directory().display(),
        project.target()
    );
    if project.target() != DEFAULT_TARGET {
        checks.add(
            NAME,
            Status::Warning,
            format!("{summary}; Bromine only builds and uploads V5 projects"),
        );
        return;
    }
    let Some(kernel) = project.kernel() else {
        checks.add(
            NAME,
            Status::Warning,
            format!("{summary}; no kernel is applied"),
        );
        return;
    };
    let summary = format!(
        "{summary}, kernel {}, templates: {}",
        kernel.version,
        project.templates().count()
    );
    match project.directory().join(MAKEFILE).is_file() {
        true => checks.add(NAME, Status::Ok, summary),
        false => checks.add(NAME, Status::Error, format!("{summary}; no {MAKEFILE}")),
    }
}

fn devices(checks: &mut Checks) {
    const NAME: &str = "Devices";
    let found = ports::find_v5_ports(PortKind::System)
        .and_then(|system| ports::find_v5_ports(PortKind::User).map(|user| (system, user)));
    match found {
        Ok((system, user)) if system.is_empty() && user.is_empty() => checks.add(
            NAME,
            Status::Warning,
            "no V5 brain or controller is connected",
        ),
        Ok((system, user)) => checks.add(
            NAME,
            Status::Ok,
            format!("system: {}; user: {}", port_list(&system), port_list(&user)),
        ),
        Err(error) => checks.add(NAME, Status::Error, format!("{error:#}")),
    }
}

fn port_list(ports: &[Port]) -> String {
    match ports {
        [] => "none".to_owned(),
        ports => ports
            .iter()
            .map(|port| match port.is_controller() {
                true => format!("{} (controller)", port.device),
                false => port.device.clone(),
            })
            .collect::<Vec<_>>()
            .join(", "),
    }
}

fn depots(checks: &mut Checks, out: &Output) {
    let conductor = match Conductor::open(out) {
        Ok(conductor) => conductor,
        Err(error) => {
            checks.add("Depots", Status::Error, format!("{error:#}"));
            return;
        }
    };
    let depots: Vec<(String, String)> = conductor
        .depots()
        .map(|(name, url)| (name.clone(), url.clone()))
        .collect();
    if depots.is_empty() {
        checks.add("Depots", Status::Warning, "no depots are configured");
    }
    for (name, url) in depots {
        let label = format!("Depot {name}");
        match conductor.check_depot(&name, &url) {
            Ok(count) => checks.add(label, Status::Ok, format!("{count} templates from {url}")),
            Err(error) => checks.add(label, Status::Warning, format!("{error:#}")),
        }
    }
}

fn pros_command(checks: &mut Checks) {
    let name = format!("`{}` command", shim::NAME);
    let default = shim::location(None).ok().filter(|path| shim::is_shim(path));
    let Some(found) = shim::on_path() else {
        let detail = match &default {
            Some(path) => format!("the shim at {} is not on PATH", path.display()),
            None => "not on PATH; `bromine shim install` adds one".to_owned(),
        };
        checks.add(name, Status::Skipped, detail);
        return;
    };
    match shim::installed(&found) {
        Ok(Some(Installed::Current)) => checks.add(
            name,
            Status::Ok,
            format!("Bromine shim at {}", found.display()),
        ),
        Ok(Some(Installed::Outdated)) => checks.add(
            name,
            Status::Warning,
            format!(
                "the Bromine shim at {} is from another version; run `bromine shim install{}`",
                found.display(),
                dir_option(&found)
            ),
        ),
        Ok(None) => match default {
            Some(path) => checks.add(
                name,
                Status::Warning,
                format!(
                    "{} comes before the Bromine shim at {} on PATH",
                    found.display(),
                    path.display()
                ),
            ),
            None => checks.add(
                name,
                Status::Ok,
                format!("{} (not Bromine)", found.display()),
            ),
        },
        Err(error) => checks.add(name, Status::Error, format!("{error:#}")),
    }
}

fn dir_option(shim_path: &Path) -> String {
    let default = shim::location(None).ok();
    match (default, shim_path.parent()) {
        (Some(default), _) if shim::same_file(&default, shim_path) => String::new(),
        (_, Some(parent)) => format!(" --dir \"{}\"", parent.display()),
        _ => String::new(),
    }
}
