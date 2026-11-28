/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Serialize;

use crate::dialect::Dialect;
use crate::model::Route;
use crate::parse;

const SOURCE_EXTENSIONS: &[&str] = &["cpp", "cc", "cxx", "hpp", "hh", "hxx", "h"];
const IMPLEMENTATION_EXTENSIONS: &[&str] = &["cpp", "cc", "cxx"];
const SKIPPED_DIRECTORIES: &[&str] = &["bin", "firmware", "build", "node_modules", "target"];
const HIDDEN_PREFIX: char = '.';

fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extensions
                .iter()
                .any(|known| known.eq_ignore_ascii_case(extension))
        })
}

pub fn is_source(path: &Path) -> bool {
    has_extension(path, SOURCE_EXTENSIONS)
}

pub fn is_implementation(path: &Path) -> bool {
    has_extension(path, IMPLEMENTATION_EXTENSIONS)
}

fn is_skipped(name: &str) -> bool {
    name.starts_with(HIDDEN_PREFIX) || SKIPPED_DIRECTORIES.contains(&name)
}

fn source_files(directory: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    let entries =
        fs::read_dir(directory).with_context(|| format!("reading {}", directory.display()))?;
    for entry in entries {
        let entry = entry.with_context(|| format!("reading {}", directory.display()))?;
        let path = entry.path();
        let name = entry.file_name();
        if entry.file_type()?.is_dir() {
            if !is_skipped(&name.to_string_lossy()) {
                source_files(&path, files)?;
            }
        } else if is_source(&path) {
            files.push(path);
        }
    }
    Ok(())
}

pub fn sources(project: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    source_files(project, &mut files)?;
    files.sort();
    Ok(files)
}

pub fn routes(project: &Path, dialect: &Dialect) -> Result<Vec<Route>> {
    let mut routes = Vec::new();
    for file in sources(project)? {
        let source =
            fs::read_to_string(&file).with_context(|| format!("reading {}", file.display()))?;
        let relative = file.strip_prefix(project).unwrap_or(&file);
        routes.extend(parse::routes(&source, relative, dialect)?);
    }
    Ok(routes)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteSummary {
    pub name: String,
    pub file: PathBuf,
    pub line: usize,
    pub segments: usize,
    pub read_only: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Listing {
    pub routes: Vec<RouteSummary>,
    pub files: Vec<PathBuf>,
}

pub fn listing(project: &Path, dialect: &Dialect) -> Result<Listing> {
    let routes = routes(project, dialect)?
        .iter()
        .map(|route| RouteSummary {
            name: route.name.clone(),
            file: route.file.clone(),
            line: route.range.line,
            segments: route.segments().count(),
            read_only: route.segments().filter(|segment| !segment.editable).count(),
        })
        .collect();
    let files = sources(project)?
        .into_iter()
        .filter(|file| is_implementation(file))
        .map(|file| {
            file.strip_prefix(project)
                .map(Path::to_path_buf)
                .unwrap_or(file)
        })
        .collect();
    Ok(Listing { routes, files })
}
