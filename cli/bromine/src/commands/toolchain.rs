/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use anyhow::{Context, Result, bail};
use bromine_toolchain::{COMPONENTS, Stage, Toolchains};
use serde::Serialize;

use crate::cli::{ToolchainCommand, ToolchainInstallArgs};
use crate::http::Http;
use crate::locations::Locations;
use crate::output::{Output, table};

pub fn run(command: ToolchainCommand, out: &Output) -> Result<()> {
    let toolchains = Locations::new()?.toolchains();
    match command {
        ToolchainCommand::Install(args) => install(&toolchains, args, out),
        ToolchainCommand::Path => path(&toolchains, out),
        ToolchainCommand::List => list(&toolchains, out),
    }
}

fn install(toolchains: &Toolchains, args: ToolchainInstallArgs, out: &Output) -> Result<()> {
    if COMPONENTS.is_empty() {
        bail!("no toolchain is pinned for this platform");
    }
    let http = Http::new();
    for component in COMPONENTS {
        let label = format!("{} {}", component.name, component.version);
        if toolchains.is_installed(component) && !args.force {
            out.info(&format!("{label} is already installed"));
            continue;
        }
        out.info(&format!("Installing {label}"));
        let mut download = out.progress(&format!("Downloading {label}"));
        toolchains.install(component, &http, &mut |stage| match stage {
            Stage::Downloading { done, total } => download.update(done, total),
            Stage::Verifying => out.debug(&format!("Verifying {}", component.file_name())),
            Stage::Extracting => out.debug(&format!("Unpacking {}", component.file_name())),
        })?;
        drop(download);
        out.info(&format!(
            "Installed {label} in {}",
            toolchains.location(component).display()
        ));
    }
    for name in toolchains.unused()? {
        if args.prune {
            toolchains.remove(&name)?;
            out.info(&format!("Removed {name}"));
        } else {
            out.info(&format!(
                "{name} is no longer used; `bromine toolchain install --prune` removes it"
            ));
        }
    }
    Ok(())
}

#[derive(Serialize)]
struct PathResult {
    installed: bool,
    directories: Vec<String>,
    path: String,
}

fn path(toolchains: &Toolchains, out: &Output) -> Result<()> {
    let directories = toolchains.bin_directories();
    let joined = std::env::join_paths(&directories)
        .context("a toolchain directory contains a separator")?
        .to_string_lossy()
        .into_owned();
    let installed = toolchains.is_complete();
    if !installed {
        out.warn("the toolchain is not installed; run `bromine toolchain install`");
    }
    let result = PathResult {
        installed,
        directories: directories
            .iter()
            .map(|d| d.display().to_string())
            .collect(),
        path: joined.clone(),
    };
    out.result("toolchain-path", &result, || joined);
    Ok(())
}

#[derive(Serialize)]
struct ComponentRow {
    name: String,
    version: String,
    installed: bool,
    pinned: bool,
    location: String,
}

fn list(toolchains: &Toolchains, out: &Output) -> Result<()> {
    let mut rows: Vec<ComponentRow> = COMPONENTS
        .iter()
        .map(|component| ComponentRow {
            name: component.name.to_owned(),
            version: component.version.to_owned(),
            installed: toolchains.is_installed(component),
            pinned: true,
            location: toolchains.location(component).display().to_string(),
        })
        .collect();
    for name in toolchains.unused()? {
        rows.push(ComponentRow {
            location: toolchains.root().join(&name).display().to_string(),
            name,
            version: String::new(),
            installed: true,
            pinned: false,
        });
    }
    out.result("toolchain-list", &rows, || {
        let cells: Vec<Vec<String>> = rows
            .iter()
            .map(|row| {
                let status = match (row.installed, row.pinned) {
                    (true, true) => "installed",
                    (false, _) => "not installed",
                    (true, false) => "unused",
                };
                vec![
                    row.name.clone(),
                    row.version.clone(),
                    status.to_owned(),
                    row.location.clone(),
                ]
            })
            .collect();
        table(&["Component", "Version", "Status", "Location"], &cells)
    });
    Ok(())
}
