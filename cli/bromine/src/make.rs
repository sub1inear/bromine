/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::env;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::locations::Locations;

const MAKE: &str = "make";
const PATH_VARIABLE: &str = "PATH";
const SHELL_VARIABLE: &str = "SHELL";
const SYSTEM_TOOLCHAIN_VARIABLE: &str = "BROMINE_SYSTEM_TOOLCHAIN";
const DISABLED: &str = "0";

pub fn run(directory: &Path, args: &[&str]) -> Result<()> {
    let mut command = command()?;
    let program = command.get_program().to_string_lossy().into_owned();
    let status = command
        .args(args)
        .current_dir(directory)
        .status()
        .with_context(|| format!("could not run `{program}`"))?;
    if !status.success() {
        bail!("`{MAKE} {}` failed ({status})", args.join(" "));
    }
    Ok(())
}

fn command() -> Result<Command> {
    if system_toolchain() {
        return Ok(Command::new(MAKE));
    }
    let toolchains = Locations::new()?.toolchains();
    if !toolchains.is_complete() {
        bail!(
            "the toolchain is not installed; run `bromine toolchain install`, or set \
             {SYSTEM_TOOLCHAIN_VARIABLE}=1 to use `{MAKE}` and `arm-none-eabi-gcc` from PATH"
        );
    }
    let mut command = Command::new(toolchains.make().unwrap_or_else(|| PathBuf::from(MAKE)));
    command.env(
        PATH_VARIABLE,
        toolchains.search_path(env::var_os(PATH_VARIABLE))?,
    );
    if cfg!(windows) {
        command.env_remove(SHELL_VARIABLE);
    }
    Ok(command)
}

fn system_toolchain() -> bool {
    env::var_os(SYSTEM_TOOLCHAIN_VARIABLE)
        .is_some_and(|value| !value.is_empty() && value != OsStr::new(DISABLED))
}
