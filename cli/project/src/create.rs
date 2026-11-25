/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::collections::BTreeSet;
use std::path::Path;

use anyhow::{Context, Result};
use glob::{MatchOptions, Pattern};
use semver::BuildMetadata;
use serde_json::{Map, Value};

use crate::paths;
use crate::project::{self, Project};
use crate::template::{DESCRIPTOR, KERNEL, Template};
use crate::version;

const GLOB_MAGIC: [char; 3] = ['*', '?', '['];
const BUILD_DIRECTORY: &str = "bin";
const FIRMWARE_DIRECTORY: &str = "firmware";

#[derive(Debug, Default)]
pub struct Options {
    pub name: String,
    pub version: String,
    pub system: Vec<String>,
    pub user: Vec<String>,
    pub supported_kernels: Option<String>,
    pub target: Option<String>,
    pub metadata: Map<String, Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    System,
    User,
}

#[derive(Debug)]
pub struct PlannedFile {
    pub source: String,
    pub archived: String,
    pub kind: FileKind,
}

#[derive(Debug)]
pub struct Plan {
    pub template: Template,
    pub files: Vec<PlannedFile>,
}

pub fn plan(root: &Path, project: Option<&Project>, options: Options) -> Result<Plan> {
    let mut supported_kernels = options.supported_kernels;
    let mut target = options.target;
    let mut excluded = BTreeSet::from([project::FILE_NAME.to_owned(), DESCRIPTOR.to_owned()]);
    excluded.extend(match_files(root, &[format!("{}@*.zip", options.name)])?);
    if let Some(project) = project {
        if supported_kernels.is_none() && options.name != KERNEL {
            supported_kernels = project.kernel().map(|kernel| {
                let mut release = kernel.parsed_version();
                release.build = BuildMetadata::EMPTY;
                format!("^{release}")
            });
        }
        target = Some(project.target().to_owned());
        excluded.extend(project.template_files());
    }

    let user = match_files(root, &options.user)?;
    let system: BTreeSet<_> = match_files(root, &options.system)?
        .difference(&user)
        .cloned()
        .collect();
    let selected = |files: &BTreeSet<String>, kind| {
        files
            .iter()
            .filter(|file| !excluded.contains(*file))
            .map(|file| PlannedFile {
                source: file.clone(),
                archived: remap(file),
                kind,
            })
            .collect::<Vec<_>>()
    };
    let mut files = selected(&user, FileKind::User);
    files.extend(selected(&system, FileKind::System));

    let listed = |kind| {
        files
            .iter()
            .filter(|f| f.kind == kind)
            .map(|f| f.archived.clone())
            .collect()
    };
    let template = Template {
        name: options.name,
        version: version::coerce(&options.version)?.to_string(),
        target,
        supported_kernels,
        metadata: options.metadata,
        system_files: listed(FileKind::System),
        user_files: listed(FileKind::User),
        ..Template::default()
    };
    files.retain(|file| paths::resolve(root, &file.source).is_file());
    Ok(Plan { template, files })
}

fn match_files(root: &Path, patterns: &[String]) -> Result<BTreeSet<String>> {
    let mut files = BTreeSet::new();
    let options = MatchOptions {
        require_literal_leading_dot: true,
        ..MatchOptions::default()
    };
    let escaped_root = Pattern::escape(&root.to_string_lossy());
    for pattern in patterns {
        if pattern.contains(GLOB_MAGIC) {
            let full = format!("{escaped_root}/{}", pattern.replace('\\', "/"));
            for path in glob::glob_with(&full, options)
                .with_context(|| format!("invalid pattern `{pattern}`"))?
            {
                let path = path?;
                if path.is_file() {
                    files.extend(paths::to_relative(root, &path));
                }
            }
        } else {
            for file in expand_braces(pattern) {
                files.insert(paths::normalize(&file)?);
            }
        }
    }
    Ok(files)
}

fn expand_braces(pattern: &str) -> Vec<String> {
    let alternatives = pattern
        .strip_suffix('}')
        .and_then(|rest| rest.rsplit_once('{'))
        .filter(|(prefix, choices)| {
            !prefix.is_empty() && !choices.is_empty() && !choices.contains(['{', '}'])
        });
    match alternatives {
        Some((prefix, choices)) => choices
            .split(',')
            .map(|choice| format!("{prefix}{choice}"))
            .collect(),
        None => vec![pattern.to_owned()],
    }
}

fn remap(file: &str) -> String {
    match file.split_once(paths::SEPARATOR) {
        Some((BUILD_DIRECTORY, rest)) if !rest.contains(paths::SEPARATOR) => {
            format!("{FIRMWARE_DIRECTORY}/{rest}")
        }
        _ => file.to_owned(),
    }
}
