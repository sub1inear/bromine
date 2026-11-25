/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

pub const SEPARATOR: char = '/';

pub fn normalize(path: &str) -> Result<String> {
    let unified = path.replace('\\', "/");
    if unified.starts_with(SEPARATOR) || unified.contains(':') {
        bail!("`{path}` is not a relative path");
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in unified.split(SEPARATOR) {
        match part {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    bail!("`{path}` leaves its directory");
                }
            }
            part => parts.push(part),
        }
    }
    if parts.is_empty() {
        bail!("`{path}` names no file");
    }
    Ok(parts.join("/"))
}

pub fn resolve(root: &Path, relative: &str) -> PathBuf {
    relative
        .split(SEPARATOR)
        .fold(root.to_path_buf(), |path, part| path.join(part))
}

pub fn stem(path: &str) -> &str {
    let name_start = path.rfind(SEPARATOR).map_or(0, |i| i + 1);
    let name = &path[name_start..];
    let leading_dots = name.len() - name.trim_start_matches('.').len();
    match name[leading_dots..].rfind('.') {
        Some(dot) => &path[..name_start + leading_dots + dot],
        None => path,
    }
}

pub fn to_relative(root: &Path, path: &Path) -> Option<String> {
    let relative = path.strip_prefix(root).ok()?;
    let parts: Vec<_> = relative
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    (!parts.is_empty()).then(|| parts.join("/"))
}
