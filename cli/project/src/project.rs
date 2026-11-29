/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::paths;
use crate::pickle;
use crate::template::{KERNEL, LOCAL_TEMPLATE_CLASS, Query, Template};
use crate::transaction::{Summary, Transaction};
use crate::version;

pub const FILE_NAME: &str = "project.pros";
pub const PROJECT_CLASS: &str = "pros.conductor.project.Project";
pub const DEFAULT_TARGET: &str = "v5";

const NEW_PROJECT_DESCRIPTION: &str = "Made with Bromine OS";
const DESCRIPTION_KEY: &str = "description";
const DEFAULT_OUTPUT: &str = "bin/output.bin";
const OUTPUT_KEY: &str = "output";
const SEARCH_DEPTH: usize = 10;

#[derive(Debug, Serialize, Deserialize)]
struct State {
    #[serde(default)]
    project_name: Option<String>,
    #[serde(default = "default_target")]
    target: String,
    #[serde(default)]
    templates: BTreeMap<String, Template>,
    #[serde(default)]
    upload_options: Map<String, Value>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

fn default_target() -> String {
    DEFAULT_TARGET.to_owned()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Action {
    NotApplicable,
    Installable,
    Upgradable,
    AlreadyInstalled,
    Downgradable,
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotApplicable => "not applicable",
            Self::Installable => "installable",
            Self::Upgradable => "an upgrade",
            Self::AlreadyInstalled => "already installed",
            Self::Downgradable => "a downgrade",
        })
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ApplyOptions {
    pub force_system: bool,
    pub force_user: bool,
    pub remove_empty_directories: bool,
}

pub trait Interaction {
    fn confirm(&mut self, question: &str, default: bool) -> bool;
    fn warn(&mut self, message: &str);
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub target: String,
    pub location: PathBuf,
    pub name: String,
    pub templates: Vec<TemplateReport>,
}

#[derive(Debug, Serialize)]
pub struct TemplateReport {
    pub name: String,
    pub version: String,
    pub origin: Option<String>,
}

#[derive(Debug)]
pub struct Project {
    file: PathBuf,
    state: State,
}

impl Project {
    pub fn find(start: &Path) -> Option<PathBuf> {
        let start = std::path::absolute(start).ok()?;
        let first = match start.is_file() {
            true => start.parent()?.to_path_buf(),
            false if start.is_dir() => start,
            false => return None,
        };
        first.ancestors().take(SEARCH_DEPTH).find_map(|dir| {
            fs::read_dir(dir)
                .ok()?
                .flatten()
                .map(|entry| entry.path())
                .find(|path| {
                    path.is_file()
                        && path
                            .file_name()
                            .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(FILE_NAME))
                })
        })
    }

    pub fn open(start: &Path) -> Result<Self> {
        let file = Self::find(start).ok_or_else(|| {
            anyhow!(
                "{} is not inside a project; run this from a project or pass --project",
                start.display()
            )
        })?;
        Self::load(&file)
    }

    pub fn load(file: &Path) -> Result<Self> {
        let mut state: State = pickle::read(file)?;
        state.target = state.target.to_lowercase();
        for template in state.templates.values_mut() {
            template.normalize()?;
        }
        Ok(Self {
            file: file.to_path_buf(),
            state,
        })
    }

    pub fn create(directory: &Path, name: &str, target: &str) -> Result<Self> {
        let project = Self {
            file: std::path::absolute(directory)?.join(FILE_NAME),
            state: State {
                project_name: Some(name.to_owned()),
                target: target.to_lowercase(),
                templates: BTreeMap::new(),
                upload_options: Map::from_iter([(
                    DESCRIPTION_KEY.to_owned(),
                    Value::from(NEW_PROJECT_DESCRIPTION),
                )]),
                extra: Map::new(),
            },
        };
        project.save()?;
        Ok(project)
    }

    pub fn save(&self) -> Result<()> {
        pickle::write(&self.file, PROJECT_CLASS, &self.state)
    }

    pub fn file(&self) -> &Path {
        &self.file
    }

    pub fn directory(&self) -> &Path {
        self.file.parent().unwrap_or(Path::new("."))
    }

    pub fn name(&self) -> String {
        self.state
            .project_name
            .clone()
            .filter(|name| !name.trim().is_empty())
            .or_else(|| {
                self.directory()
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| KERNEL.to_owned())
    }

    pub fn target(&self) -> &str {
        &self.state.target
    }

    pub fn templates(&self) -> impl Iterator<Item = &Template> {
        self.state.templates.values()
    }

    pub fn template(&self, name: &str) -> Option<&Template> {
        self.state.templates.get(name)
    }

    pub fn kernel(&self) -> Option<&Template> {
        self.template(KERNEL)
    }

    pub fn kernel_version(&self) -> Option<Version> {
        self.kernel().map(Template::parsed_version)
    }

    pub fn output(&self) -> &str {
        self.kernel()
            .and_then(|kernel| kernel.metadata_str(OUTPUT_KEY))
            .unwrap_or(DEFAULT_OUTPUT)
    }

    pub fn kernel_metadata(&self, key: &str) -> Option<&str> {
        self.kernel().and_then(|kernel| kernel.metadata_str(key))
    }

    pub fn upload_options(&self) -> &Map<String, Value> {
        &self.state.upload_options
    }

    pub fn upload_options_mut(&mut self) -> &mut Map<String, Value> {
        &mut self.state.upload_options
    }

    pub fn installed_matching(&self, query: &Query) -> Vec<&Template> {
        self.templates()
            .filter(|template| template.satisfies(query, None))
            .collect()
    }

    pub fn template_files(&self) -> BTreeSet<String> {
        self.templates()
            .flat_map(|t| t.system_files.iter().chain(&t.user_files))
            .filter_map(|file| paths::normalize(file).ok())
            .collect()
    }

    pub fn report(&self) -> Report {
        Report {
            target: self.state.target.clone(),
            location: self.directory().to_path_buf(),
            name: self.name(),
            templates: self
                .templates()
                .map(|t| TemplateReport {
                    name: t.name.clone(),
                    version: t.version.clone(),
                    origin: t.origin().map(str::to_owned),
                })
                .collect(),
        }
    }

    pub fn action_for(&self, template: &Template) -> Action {
        if template.target.as_deref() != Some(self.target()) {
            return Action::NotApplicable;
        }
        let installed = self
            .templates()
            .find(|current| current.name == template.name);
        if template.name != KERNEL {
            let supported = match self.kernel_version() {
                Some(kernel) => template.supports_kernel(&kernel),
                None => template.supported_kernels.is_none(),
            };
            if !supported {
                return if installed.is_some() {
                    Action::AlreadyInstalled
                } else {
                    Action::NotApplicable
                };
            }
        }
        let Some(current) = installed else {
            return Action::Installable;
        };
        if current.identifier() == template.identifier() {
            return Action::AlreadyInstalled;
        }
        match version::newest(&template.parsed_version(), &current.parsed_version()) {
            Ordering::Greater => Action::Upgradable,
            Ordering::Less => Action::Downgradable,
            Ordering::Equal => Action::AlreadyInstalled,
        }
    }

    pub fn apply(
        &mut self,
        template: &Template,
        options: ApplyOptions,
        interaction: &mut dyn Interaction,
    ) -> Result<Summary> {
        if template.target.as_deref() != Some(self.target()) {
            bail!(
                "{} targets {}, not {}",
                template,
                template.target.as_deref().unwrap_or("nothing"),
                self.target()
            );
        }
        let source = template_source(template)?;
        let mut template = template.clone();
        let mut transaction = Transaction::new(self.directory());

        let mut installed_user_files = BTreeSet::new();
        for (key, current) in &self.state.templates {
            if *key != template.name && current.name != template.name {
                continue;
            }
            for file in &current.system_files {
                transaction.remove(file)?;
            }
            for file in &current.user_files {
                installed_user_files.insert(paths::normalize(file)?);
                if options.force_user {
                    transaction.remove(file)?;
                }
            }
        }

        let user_files = template
            .user_files
            .iter()
            .map(|f| paths::normalize(f))
            .collect::<Result<Vec<_>>>()?;
        let deprecated: Vec<String> = installed_user_files
            .iter()
            .filter(|file| transaction.exists(file) && !user_files.contains(*file))
            .cloned()
            .collect();
        if !deprecated.is_empty() {
            let question = format!(
                "These user files are no longer part of {}: {}. Remove them?",
                template.identifier(),
                deprecated.join(", ")
            );
            if options.force_user || interaction.confirm(&question, false) {
                for file in &deprecated {
                    transaction.remove(file)?;
                }
            } else {
                interaction.warn(&format!(
                    "Keeping deprecated user files; see the release notes of {} for how to migrate",
                    template.identifier()
                ));
                template.user_files.extend(deprecated);
            }
        }

        for file in &user_files {
            if !paths::resolve(&source, file).is_file() {
                continue;
            }
            let has_counterpart = user_files
                .iter()
                .any(|other| paths::stem(other) == paths::stem(file) && transaction.exists(other));
            if options.force_user || !has_counterpart {
                transaction.add(file, &source)?;
            }
        }

        if !options.force_system
            && template
                .system_files
                .iter()
                .any(|file| transaction.exists(file))
        {
            let question = format!(
                "Some files {} needs already exist in the project. Overwrite them?",
                template.identifier()
            );
            if !interaction.confirm(&question, false) {
                bail!(
                    "not applying {}: files it needs already exist (use --force-system to overwrite)",
                    template
                );
            }
        }
        for file in &template.system_files {
            transaction.add(file, &source)?;
        }

        let summary = transaction.commit(options.remove_empty_directories)?;
        template.extra.insert(
            pickle::PY_OBJECT.to_owned(),
            Value::String(LOCAL_TEMPLATE_CLASS.to_owned()),
        );
        self.state.templates.insert(template.name.clone(), template);
        self.save()?;
        Ok(summary)
    }

    pub fn remove(
        &mut self,
        name: &str,
        remove_user: bool,
        remove_empty_directories: bool,
    ) -> Result<Summary> {
        let template = self
            .state
            .templates
            .get(name)
            .with_context(|| format!("{name} is not installed"))?;
        let mut transaction = Transaction::new(self.directory());
        let user_files = if remove_user {
            template.user_files.as_slice()
        } else {
            &[]
        };
        for file in template.system_files.iter().chain(user_files) {
            transaction.remove(file)?;
        }
        let summary = transaction.commit(remove_empty_directories)?;
        self.state.templates.remove(name);
        self.save()?;
        Ok(summary)
    }
}

fn template_source(template: &Template) -> Result<PathBuf> {
    let location = template
        .location
        .as_deref()
        .with_context(|| format!("{template} has no local copy"))?;
    let path = PathBuf::from(location);
    if !path.is_dir() {
        bail!("the local copy of {template} is missing ({location})");
    }
    Ok(path)
}
