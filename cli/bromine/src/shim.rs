/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::cli::PROS_CLI_VERSION;
use crate::executables;

pub const NAME: &str = "pros";
const MARKER: &[u8] = b"bromine-pros-shim:3e9a61c4";
const VERSION_FLAG: &str = "--version";
const MACHINE_OUTPUT_FLAG: &str = "--machine-output";
const ROOT_OPTIONS_WITH_VALUES: [(&str, usize); 3] = [("-l", 1), ("--log", 1), ("--logfile", 2)];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Installed {
    Current,
    Outdated,
}

pub fn invoked_as_shim() -> bool {
    env::args_os()
        .next()
        .as_deref()
        .map(Path::new)
        .and_then(Path::file_stem)
        .is_some_and(|stem| stem.eq_ignore_ascii_case(NAME))
}

pub fn version_text(args: &[String]) -> Option<String> {
    let mut machine_output = false;
    let mut skip = 0;
    for arg in args.iter().skip(1) {
        if skip > 0 {
            skip -= 1;
            continue;
        }
        match arg.as_str() {
            VERSION_FLAG if machine_output => return Some(PROS_CLI_VERSION.to_owned()),
            VERSION_FLAG => return Some(format!("{NAME}, version {PROS_CLI_VERSION}")),
            MACHINE_OUTPUT_FLAG => machine_output = true,
            option if option.starts_with('-') => {
                skip = ROOT_OPTIONS_WITH_VALUES
                    .iter()
                    .find(|(name, _)| *name == option)
                    .map_or(0, |(_, values)| *values);
            }
            _ => return None,
        }
    }
    None
}

pub fn file_name() -> String {
    format!("{NAME}{}", env::consts::EXE_SUFFIX)
}

pub fn executable() -> Result<PathBuf> {
    env::current_exe().context("could not locate the bromine executable")
}

pub fn default_directory() -> Result<PathBuf> {
    let exe = executable()?;
    exe.parent()
        .map(Path::to_path_buf)
        .context("the bromine executable has no parent directory")
}

pub fn location(directory: Option<&Path>) -> Result<PathBuf> {
    let directory = match directory {
        Some(directory) => directory.to_path_buf(),
        None => default_directory()?,
    };
    Ok(std::path::absolute(&directory)?.join(file_name()))
}

pub fn is_shim(path: &Path) -> bool {
    fs::read(path).is_ok_and(|bytes| bytes.windows(MARKER.len()).any(|window| window == MARKER))
}

pub fn installed(path: &Path) -> Result<Option<Installed>> {
    if !is_shim(path) {
        return Ok(None);
    }
    let current = fs::read(executable()?).context("reading the bromine executable")?;
    let shim = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    Ok(Some(match shim == current {
        true => Installed::Current,
        false => Installed::Outdated,
    }))
}

pub fn install(target: &Path) -> Result<bool> {
    if target.symlink_metadata().is_ok() {
        match installed(target)? {
            Some(Installed::Current) => return Ok(false),
            Some(Installed::Outdated) => fs::remove_file(target)
                .with_context(|| format!("removing the old shim {}", target.display()))?,
            None => bail!(
                "{} exists and is not a Bromine shim; it was left alone (choose another \
                 directory with --dir)",
                target.display()
            ),
        }
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
    }
    link(&executable()?, target).with_context(|| format!("creating {}", target.display()))?;
    Ok(true)
}

pub fn uninstall(target: &Path) -> Result<bool> {
    if target.symlink_metadata().is_err() {
        return Ok(false);
    }
    if !is_shim(target) {
        bail!(
            "{} is not a Bromine shim; it was left alone",
            target.display()
        );
    }
    fs::remove_file(target).with_context(|| format!("removing {}", target.display()))?;
    Ok(true)
}

pub fn on_path() -> Option<PathBuf> {
    executables::find(NAME)
}

pub fn same_file(first: &Path, second: &Path) -> bool {
    match (fs::canonicalize(first), fs::canonicalize(second)) {
        (Ok(first), Ok(second)) => first == second,
        _ => false,
    }
}

#[cfg(unix)]
fn link(exe: &Path, target: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(exe, target)
}

#[cfg(not(unix))]
fn link(exe: &Path, target: &Path) -> std::io::Result<()> {
    fs::hard_link(exe, target).or_else(|_| fs::copy(exe, target).map(|_| ()))
}
