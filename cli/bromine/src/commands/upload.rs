/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use bromine_project::Project;
use bromine_serial::device::{AfterUpload, Device, QSPI_ADDRESS};
use bromine_serial::ports::PortKind;
use bromine_serial::upload::{
    self, DEFAULT_DESCRIPTION, HOT_ADDRESS, ICONS, Library, Program, WriteOrder, parse_ini,
};
use clap::ValueEnum;
use serde::Serialize;
use serde_json::Value;

use crate::cli::{After, Icon, LsusbArgs, SLOTS, Target, UploadArgs};
use crate::output::Output;

use super::serial::{SerialReporter, resolve_v5_port};

const RESULT_KIND: &str = "upload";
const LSUSB_KIND: &str = "lsusb";
const V5_TARGET: &str = "v5";
const DEFAULT_SLOT: u8 = 1;
const HOT_OUTPUT: &str = "hot_output";
const COLD_OUTPUT: &str = "cold_output";
const HOT_ADDR: &str = "hot_addr";
const COLD_ADDR: &str = "cold_addr";
const OPTION_PORT: &str = "port";
const OPTION_SLOT: &str = "slot";
const OPTION_ICON: &str = "icon";
const OPTION_DESCRIPTION: &str = "description";
const OPTION_AFTER: &str = "after";

#[derive(Serialize)]
struct Uploaded {
    port: String,
    slot: u8,
    name: String,
    hot_cold: bool,
}

pub fn upload(args: UploadArgs, out: &Output) -> Result<()> {
    if args.target == Some(Target::Cortex) {
        bail!("Bromine only supports the V5; cortex projects need pros-cli");
    }
    let (program, port) = prepare(&args)?;
    out.debug(&format!(
        "Program: {} bytes at 0x{:08x}",
        program.data.len(),
        program.address
    ));
    if let Some(library) = &program.library {
        out.debug(&format!(
            "Library: {} bytes at 0x{:08x}, {}",
            library.data.len(),
            library.address,
            upload::cold_hash(&library.templates)
        ));
    }
    let Some(port) = resolve_v5_port(port.as_deref(), PortKind::System, false, out)? else {
        bail!("No port provided or located. Make sure to specify --target if needed.");
    };
    let finished = match &program.file_name {
        Some(file) => format!("Finished uploading \"{}\" ({file}) to V5", program.name),
        None => format!("Finished uploading \"{}\" to V5", program.name),
    };
    let result = Uploaded {
        port: port.name.clone(),
        slot: program.slot,
        name: program.name.clone(),
        hot_cold: program.library.is_some(),
    };
    let mut device = Device::open(&port.name)?;
    let mut reporter = SerialReporter::new(out);
    upload::upload(&mut device, program, &mut reporter)?;
    drop(reporter);
    out.result(RESULT_KIND, &result, || finished);
    Ok(())
}

fn prepare(args: &UploadArgs) -> Result<(Program, Option<String>)> {
    let is_project = args.path.as_deref().is_none_or(Path::is_dir);
    if !is_project {
        return prepare_file(args);
    }
    let start = args
        .project
        .clone()
        .or_else(|| args.path.clone())
        .unwrap_or_else(|| PathBuf::from("."));
    let project = Project::open(&start)?;
    if project.target() != V5_TARGET {
        bail!("Bromine only supports the V5; cortex projects need pros-cli");
    }
    let options = project.upload_options();
    let slot = match args.slot {
        Some(slot) => slot,
        None => option_slot(options.get(OPTION_SLOT))?.unwrap_or(DEFAULT_SLOT),
    };
    let icon = match args.icon {
        Some(icon) => icon_file(icon_name(icon))?,
        None => match options.get(OPTION_ICON).and_then(Value::as_str) {
            Some(name) => icon_file(name)?,
            None => icon_file(icon_name(Icon::Pros))?,
        },
    };
    let description = args
        .description
        .clone()
        .or_else(|| option_str(options.get(OPTION_DESCRIPTION)))
        .unwrap_or_else(|| DEFAULT_DESCRIPTION.to_owned());
    let after = match after(args) {
        Some(after) => after,
        None => match option_str(options.get(OPTION_AFTER)) {
            Some(name) => After::from_str(&name, true)
                .map_err(|_| anyhow!("invalid upload option after: {name}"))?,
            None => After::Screen,
        },
    };
    let port = args
        .port
        .clone()
        .or_else(|| option_str(options.get(OPTION_PORT)));
    let name = args.name.clone().unwrap_or_else(|| project.name());

    let directory = project.directory();
    let monolith = directory.join(project.output());
    let hot_cold = match (
        project.kernel_metadata(HOT_OUTPUT),
        project.kernel_metadata(COLD_OUTPUT),
    ) {
        (Some(hot), Some(cold)) => {
            let hot = directory.join(hot);
            let cold = directory.join(cold);
            prefer_hot_cold(&monolith, &hot, &cold).then_some((hot, cold))
        }
        _ => None,
    };
    let kernel = project.kernel();
    let (data, address, library, file) = match hot_cold {
        Some((hot, cold)) => (
            read(&hot)?,
            kernel_address(kernel, HOT_ADDR, HOT_ADDRESS),
            Some(Library {
                data: read(&cold)?,
                templates: project.templates().map(|t| t.name.clone()).collect(),
                address: kernel_address(kernel, COLD_ADDR, QSPI_ADDRESS),
            }),
            hot,
        ),
        None => {
            if !monolith.exists() {
                bail!("No output files were found! Have you built your project?");
            }
            (read(&monolith)?, QSPI_ADDRESS, None, monolith)
        }
    };
    let program = Program {
        name: name.replace('@', "_"),
        file_name: file_name(&file),
        slot,
        data,
        address,
        library,
        icon,
        description,
        ide_version: kernel
            .map(|k| k.version.clone())
            .unwrap_or_else(cli_version),
        program_version: args.program_version.clone(),
        ini_overrides: ini_overrides(args.ini_config.as_deref())?,
        after: after_action(after),
        compress: !args.no_compress_bin,
        order: write_order(args.quirk)?,
    };
    Ok((program, port))
}

fn prepare_file(args: &UploadArgs) -> Result<(Program, Option<String>)> {
    let Some(path) = &args.path else {
        bail!("Specify a file to upload or set the cwd inside a PROS project");
    };
    let name = args.name.clone().unwrap_or_else(|| {
        path.file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default()
    });
    let icon = icon_file(icon_name(args.icon.unwrap_or(Icon::Pros)))?;
    let program = Program {
        name: name.replace('@', "_"),
        file_name: file_name(path),
        slot: args.slot.unwrap_or(DEFAULT_SLOT),
        data: read(path)?,
        address: QSPI_ADDRESS,
        library: None,
        icon,
        description: args
            .description
            .clone()
            .unwrap_or_else(|| DEFAULT_DESCRIPTION.to_owned()),
        ide_version: cli_version(),
        program_version: args.program_version.clone(),
        ini_overrides: ini_overrides(args.ini_config.as_deref())?,
        after: after_action(after(args).unwrap_or(After::Screen)),
        compress: !args.no_compress_bin,
        order: write_order(args.quirk)?,
    };
    Ok((program, args.port.clone()))
}

fn write_order(quirk: i64) -> Result<WriteOrder> {
    WriteOrder::from_quirk(quirk).ok_or_else(|| anyhow!("Unknown quirk option: {quirk}"))
}

fn prefer_hot_cold(monolith: &Path, hot: &Path, cold: &Path) -> bool {
    if !hot.exists() || !cold.exists() {
        return false;
    }
    let modified = |path: &Path| fs::metadata(path).and_then(|m| m.modified()).ok();
    match (modified(monolith), modified(hot)) {
        (None, _) => true,
        (Some(monolith), Some(hot)) => hot > monolith,
        (Some(_), None) => false,
    }
}

fn after(args: &UploadArgs) -> Option<After> {
    if let Some(after) = args.after {
        return Some(after);
    }
    if args.run_after {
        return Some(After::Run);
    }
    if args.execute {
        return Some(After::None);
    }
    None
}

fn after_action(after: After) -> AfterUpload {
    match after {
        After::Run => AfterUpload::RunProgram,
        After::Screen => AfterUpload::ShowRunScreen,
        After::None => AfterUpload::DoNothing,
    }
}

fn icon_name(icon: Icon) -> &'static str {
    match icon {
        Icon::Pros => "pros",
        Icon::Pizza => "pizza",
        Icon::Planet => "planet",
        Icon::Alien => "alien",
        Icon::Ufo => "ufo",
        Icon::Robot => "robot",
        Icon::Clawbot => "clawbot",
        Icon::Question => "question",
        Icon::X => "X",
        Icon::Power => "power",
    }
}

fn icon_file(name: &str) -> Result<String> {
    ICONS
        .iter()
        .find(|(icon, _)| *icon == name)
        .map(|(_, file)| (*file).to_owned())
        .ok_or_else(|| anyhow!("unknown icon {name}"))
}

fn option_str(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(text) => Some(text.clone()),
        Value::Null => None,
        other => Some(other.to_string()),
    }
}

fn option_slot(value: Option<&Value>) -> Result<Option<u8>> {
    let Some(text) = option_str(value) else {
        return Ok(None);
    };
    text.trim()
        .parse()
        .ok()
        .filter(|slot| SLOTS.contains(slot))
        .map(Some)
        .ok_or_else(|| {
            anyhow!(
                "invalid upload option slot: {text} (use {} to {})",
                SLOTS.start(),
                SLOTS.end()
            )
        })
}

fn kernel_address(kernel: Option<&bromine_project::Template>, key: &str, default: u32) -> u32 {
    kernel
        .and_then(|k| k.metadata.get(key))
        .and_then(|value| match value {
            Value::Number(number) => number.as_u64(),
            Value::String(text) => text.trim().parse().ok(),
            _ => None,
        })
        .and_then(|value| u32::try_from(value).ok())
        .unwrap_or(default)
}

fn ini_overrides(path: Option<&Path>) -> Result<BTreeMap<String, Vec<(String, String)>>> {
    match path {
        Some(path) => {
            let text =
                fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
            Ok(parse_ini(&text))
        }
        None => Ok(BTreeMap::new()),
    }
}

fn read(path: &Path) -> Result<Vec<u8>> {
    fs::read(path).with_context(|| format!("reading {}", path.display()))
}

fn file_name(path: &Path) -> Option<String> {
    path.file_name().map(|n| n.to_string_lossy().into_owned())
}

fn cli_version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

#[derive(Serialize)]
struct PortRow {
    device: String,
    desc: String,
    controller: bool,
}

#[derive(Serialize)]
struct PortReport {
    device_type: &'static str,
    devices: Vec<PortRow>,
}

fn port_rows(kind: PortKind) -> Result<Vec<PortRow>> {
    Ok(bromine_serial::ports::find_v5_ports(kind)?
        .into_iter()
        .map(|port| PortRow {
            controller: port.is_controller(),
            device: port.device,
            desc: port.description,
        })
        .collect())
}

pub fn lsusb(args: LsusbArgs, out: &Output) -> Result<()> {
    if args.target == Some(Target::Cortex) {
        bail!("Bromine only supports the V5; cortex devices need pros-cli");
    }
    let reports = [
        (
            "VEX EDR V5 System Ports",
            PortReport {
                device_type: "v5/system",
                devices: port_rows(PortKind::System)?,
            },
        ),
        (
            "VEX EDR V5 User Ports",
            PortReport {
                device_type: "v5/user",
                devices: port_rows(PortKind::User)?,
            },
        ),
    ];
    let data: Vec<&PortReport> = reports.iter().map(|(_, report)| report).collect();
    out.result(LSUSB_KIND, &data, || {
        reports
            .iter()
            .map(|(header, report)| match report.devices.as_slice() {
                [] => format!("There are no connected {header}"),
                devices => format!(
                    "{header}:\n{}",
                    devices
                        .iter()
                        .map(|p| format!("{} - {}", p.device, p.desc))
                        .collect::<Vec<_>>()
                        .join("\n")
                ),
            })
            .collect::<Vec<_>>()
            .join("\n")
    });
    Ok(())
}
