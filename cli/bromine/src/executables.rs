/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::env;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

pub const PATH_VARIABLE: &str = "PATH";
#[cfg(windows)]
const PATHEXT_VARIABLE: &str = "PATHEXT";
#[cfg(windows)]
const DEFAULT_PATHEXT: &str = ".COM;.EXE;.BAT;.CMD";
#[cfg(windows)]
const PATHEXT_SEPARATOR: char = ';';
#[cfg(unix)]
const EXECUTE_BITS: u32 = 0o111;

pub fn find(name: &str) -> Option<PathBuf> {
    find_in(name, env::var_os(PATH_VARIABLE).as_deref())
}

pub fn find_in(name: &str, path: Option<&OsStr>) -> Option<PathBuf> {
    env::split_paths(path?)
        .filter(|directory| !directory.as_os_str().is_empty())
        .find_map(|directory| candidates(&directory, name).find(|c| is_executable(c)))
}

#[cfg(windows)]
fn candidates(directory: &Path, name: &str) -> impl Iterator<Item = PathBuf> {
    let extensions = env::var(PATHEXT_VARIABLE).unwrap_or_else(|_| DEFAULT_PATHEXT.to_owned());
    let has_extension = Path::new(name).extension().is_some();
    let mut names: Vec<OsString> = Vec::new();
    if has_extension {
        names.push(OsString::from(name));
    }
    names.extend(
        extensions
            .split(PATHEXT_SEPARATOR)
            .filter(|extension| !extension.is_empty())
            .map(|extension| OsString::from(format!("{name}{}", extension.to_lowercase()))),
    );
    let directory = directory.to_path_buf();
    names.into_iter().map(move |name| directory.join(name))
}

#[cfg(not(windows))]
fn candidates(directory: &Path, name: &str) -> impl Iterator<Item = PathBuf> {
    std::iter::once(directory.join(OsString::from(name)))
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & EXECUTE_BITS != 0)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}
