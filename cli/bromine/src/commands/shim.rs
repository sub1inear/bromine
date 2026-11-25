/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::path::Path;

use anyhow::Result;
use serde::Serialize;

use crate::cli::{ShimArgs, ShimCommand};
use crate::output::Output;
use crate::shim;

const SHIM_KIND: &str = "shim";

#[derive(Serialize)]
struct ShimReport {
    path: String,
    installed: bool,
    changed: bool,
    on_path: Option<String>,
}

pub fn run(command: ShimCommand, out: &Output) -> Result<()> {
    match command {
        ShimCommand::Install(args) => install(args, out),
        ShimCommand::Uninstall(args) => uninstall(args, out),
    }
}

fn install(args: ShimArgs, out: &Output) -> Result<()> {
    let target = shim::location(args.dir.as_deref())?;
    let changed = shim::install(&target)?;
    let on_path = shim::on_path();
    match &on_path {
        Some(found) if shim::same_file(found, &target) => {}
        Some(found) => out.warn(&format!(
            "{} comes first on PATH, so `{}` still runs it",
            found.display(),
            shim::NAME
        )),
        None => out.warn(&format!(
            "{} is not on PATH; add it to run `{}`",
            parent(&target),
            shim::NAME
        )),
    }
    report(
        &target,
        true,
        changed,
        on_path.as_deref(),
        out,
        || match changed {
            true => format!("Installed {}", target.display()),
            false => format!("{} is already installed", target.display()),
        },
    );
    Ok(())
}

fn uninstall(args: ShimArgs, out: &Output) -> Result<()> {
    let target = shim::location(args.dir.as_deref())?;
    let changed = shim::uninstall(&target)?;
    let on_path = shim::on_path();
    report(
        &target,
        false,
        changed,
        on_path.as_deref(),
        out,
        || match changed {
            true => format!("Removed {}", target.display()),
            false => format!("There is no shim at {}", target.display()),
        },
    );
    Ok(())
}

fn report(
    target: &Path,
    installed: bool,
    changed: bool,
    on_path: Option<&Path>,
    out: &Output,
    human: impl FnOnce() -> String,
) {
    let data = ShimReport {
        path: target.display().to_string(),
        installed,
        changed,
        on_path: on_path.map(|path| path.display().to_string()),
    };
    out.result(SHIM_KIND, &data, human);
}

fn parent(path: &Path) -> String {
    path.parent()
        .map_or_else(String::new, |parent| parent.display().to_string())
}
