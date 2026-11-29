/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::create::{self, NewRoute};
use crate::dialect::{self, DIALECTS, Dialect};
use crate::discover::{self, Listing};
use crate::edit::{self, Edit};
use crate::export::{self, Exported, Output};
use crate::files;
use crate::model::Route;
use crate::session::find_route;

const HISTORY_LIMIT: usize = 100;
const TEMPORARY_SUFFIX: &str = ".bromine-path.tmp";
const LISTING_INTERVAL: Duration = Duration::from_secs(2);
const CHANGED_SINCE_READ: &str =
    "the file changed on disk since it was read, so the route was reloaded";
const CHANGED_SINCE_EDIT: &str =
    "the file changed on disk since the edit, so the undo history was cleared";

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum FromPath {
    Edit { edit: Edit },
    Open { file: PathBuf, name: String },
    Create { file: PathBuf, name: String },
    Export { to: String },
    Undo,
    Redo,
}

#[derive(Serialize)]
pub struct RouteEntry {
    name: String,
    file: PathBuf,
    label: PathBuf,
    line: usize,
}

#[derive(Serialize)]
struct SourceFile {
    file: PathBuf,
    label: PathBuf,
}

#[derive(Serialize)]
pub struct ExportTarget {
    pub to: String,
    pub label: String,
}

pub fn route_entries(project: &Path, listing: &Listing) -> Vec<RouteEntry> {
    listing
        .routes
        .iter()
        .map(|route| RouteEntry {
            name: route.name.clone(),
            file: project.join(&route.file),
            label: route.file.clone(),
            line: route.line,
        })
        .collect()
}

pub fn export_targets(project: &Path, templates: &[PathBuf]) -> Vec<ExportTarget> {
    DIALECTS
        .iter()
        .map(|dialect| ExportTarget {
            to: dialect.name.to_owned(),
            label: dialect.template.to_owned(),
        })
        .chain(templates.iter().map(|template| ExportTarget {
            to: project.join(template).to_string_lossy().into_owned(),
            label: template.to_string_lossy().into_owned(),
        }))
        .collect()
}

#[derive(Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum ToPath {
    Route {
        file: PathBuf,
        name: String,
        route: Option<Route>,
        error: Option<String>,
    },
    Routes {
        routes: Vec<RouteEntry>,
        files: Vec<SourceFile>,
        exports: Vec<ExportTarget>,
    },
    Exported {
        to: String,
        code: String,
        unconverted: Vec<usize>,
        insert: bool,
    },
    History {
        can_undo: bool,
        can_redo: bool,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Target {
    file: PathBuf,
    name: String,
}

struct Change {
    file: PathBuf,
    before: String,
    after: String,
}

#[derive(Clone, Copy)]
enum Step {
    Undo,
    Redo,
}

pub type Stamp = (PathBuf, Option<SystemTime>, u64);

pub struct PathHost {
    project: PathBuf,
    root: PathBuf,
    dialect: &'static Dialect,
    target: Option<Target>,
    seen: Option<String>,
    undo: Vec<Change>,
    redo: Vec<Change>,
    stamps: Option<Vec<Stamp>>,
    listed_at: Option<Instant>,
}

fn describe(error: &anyhow::Error) -> String {
    format!("{error:#}")
}

fn read(file: &Path) -> Result<String> {
    fs::read_to_string(file).with_context(|| format!("cannot read {}", file.display()))
}

fn write(file: &Path, text: &str) -> Result<()> {
    let mut temporary = file.as_os_str().to_os_string();
    temporary.push(TEMPORARY_SUFFIX);
    let temporary = PathBuf::from(temporary);
    fs::write(&temporary, text).with_context(|| format!("cannot write {}", file.display()))?;
    fs::rename(&temporary, file).map_err(|error| {
        fs::remove_file(&temporary).ok();
        anyhow::Error::new(error).context(format!("cannot write {}", file.display()))
    })
}

pub fn stamps(project: &Path) -> Vec<Stamp> {
    discover::sources(project)
        .unwrap_or_default()
        .into_iter()
        .chain(discover::templates(project).unwrap_or_default())
        .map(|file| {
            let metadata = fs::metadata(&file).ok();
            let modified = metadata
                .as_ref()
                .and_then(|metadata| metadata.modified().ok());
            let length = metadata.map_or(0, |metadata| metadata.len());
            (file, modified, length)
        })
        .collect()
}

impl PathHost {
    pub fn new(project: &Path, dialect: &'static Dialect) -> Result<Self> {
        let project = std::path::absolute(project)?;
        let root = files::canonical(&project)
            .with_context(|| format!("cannot open project {}", project.display()))?;
        Ok(Self {
            project,
            root,
            dialect,
            target: None,
            seen: None,
            undo: Vec::new(),
            redo: Vec::new(),
            stamps: None,
            listed_at: None,
        })
    }

    pub fn start(&mut self) -> Vec<String> {
        let mut out = Vec::new();
        self.list(&mut out, true);
        self.history(&mut out);
        out
    }

    pub fn receive(&mut self, text: &str) -> Vec<String> {
        let mut out = Vec::new();
        match serde_json::from_str::<FromPath>(text) {
            Ok(FromPath::Edit { edit }) => self.edit(&mut out, &edit),
            Ok(FromPath::Open { file, name }) => self.open(&mut out, &file, name),
            Ok(FromPath::Create { file, name }) => self.create(&mut out, &file, &name),
            Ok(FromPath::Export { to }) => self.export(&mut out, to),
            Ok(FromPath::Undo) => self.step(&mut out, Step::Undo),
            Ok(FromPath::Redo) => self.step(&mut out, Step::Redo),
            Err(error) => Self::send(
                &mut out,
                &ToPath::Error {
                    message: format!("unknown message: {error}"),
                },
            ),
        }
        out
    }

    pub fn poll(&mut self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(target) = &self.target
            && fs::read_to_string(&target.file).ok() != self.seen
        {
            self.sync(&mut out, None);
        }
        if self
            .listed_at
            .is_none_or(|listed| listed.elapsed() >= LISTING_INTERVAL)
        {
            self.list(&mut out, false);
        }
        out
    }

    fn send(out: &mut Vec<String>, message: &ToPath) {
        if let Ok(text) = serde_json::to_string(message) {
            out.push(text);
        }
    }

    fn resolve(&self, file: &Path) -> Result<PathBuf> {
        let file = self.project.join(file);
        let canonical =
            files::canonical(&file).with_context(|| format!("cannot open {}", file.display()))?;
        if !canonical.starts_with(&self.root) || !discover::is_source(&canonical) {
            bail!("{} is not a source file in the project", file.display());
        }
        Ok(file)
    }

    fn sync(&mut self, out: &mut Vec<String>, error: Option<String>) {
        let Some(target) = self.target.clone() else {
            return;
        };
        let (route, error) = match read(&target.file) {
            Ok(text) => {
                let route = find_route(&text, &target.file, &target.name, self.dialect);
                self.seen = Some(text);
                match route {
                    Ok(route) => (Some(route), error),
                    Err(problem) => (None, error.or_else(|| Some(describe(&problem)))),
                }
            }
            Err(problem) => {
                self.seen = None;
                (None, error.or_else(|| Some(describe(&problem))))
            }
        };
        Self::send(
            out,
            &ToPath::Route {
                file: target.file,
                name: target.name,
                route,
                error,
            },
        );
    }

    fn history(&self, out: &mut Vec<String>) {
        Self::send(
            out,
            &ToPath::History {
                can_undo: !self.undo.is_empty(),
                can_redo: !self.redo.is_empty(),
            },
        );
    }

    fn list(&mut self, out: &mut Vec<String>, force: bool) {
        self.listed_at = Some(Instant::now());
        let stamps = stamps(&self.project);
        if !force && self.stamps.as_ref() == Some(&stamps) {
            return;
        }
        self.stamps = Some(stamps);
        match discover::listing(&self.project, self.dialect) {
            Ok(listing) => Self::send(out, &self.routes(listing)),
            Err(error) => Self::send(
                out,
                &ToPath::Error {
                    message: describe(&error),
                },
            ),
        }
    }

    fn routes(&self, listing: Listing) -> ToPath {
        ToPath::Routes {
            routes: route_entries(&self.project, &listing),
            files: listing
                .files
                .into_iter()
                .map(|file| SourceFile {
                    file: self.project.join(&file),
                    label: file,
                })
                .collect(),
            exports: export_targets(&self.project, &listing.templates),
        }
    }

    fn output(&self, to: &str) -> Result<Output> {
        if let Some(dialect) = dialect::named(to) {
            return Ok(Output::Dialect(dialect));
        }
        let file = self.project.join(to);
        let canonical =
            files::canonical(&file).with_context(|| format!("cannot open {}", file.display()))?;
        if !canonical.starts_with(&self.root) || !discover::is_template(&canonical) {
            bail!("{} is not a route template in the project", file.display());
        }
        Output::resolve(to, &self.project)
    }

    fn try_export(&self, to: &str) -> Result<Exported> {
        let target = self.target.as_ref().context("no route is open")?;
        let text = read(&target.file)?;
        let route = find_route(&text, &target.file, &target.name, self.dialect)?;
        Ok(export::export(&text, &route, &self.output(to)?))
    }

    fn export(&self, out: &mut Vec<String>, to: String) {
        match self.try_export(&to) {
            Ok(exported) => Self::send(
                out,
                &ToPath::Exported {
                    to,
                    code: exported.code,
                    unconverted: exported.unconverted,
                    insert: false,
                },
            ),
            Err(error) => Self::send(
                out,
                &ToPath::Error {
                    message: describe(&error),
                },
            ),
        }
    }

    fn record(&mut self, file: &Path, before: String, after: String) -> Result<()> {
        if before == after {
            return Ok(());
        }
        write(file, &after)?;
        self.undo.push(Change {
            file: file.to_path_buf(),
            before,
            after,
        });
        if self.undo.len() > HISTORY_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
        Ok(())
    }

    fn open(&mut self, out: &mut Vec<String>, file: &Path, name: String) {
        match self.resolve(file) {
            Ok(file) => {
                self.target = Some(Target { file, name });
                self.seen = None;
                self.sync(out, None);
            }
            Err(error) => Self::send(
                out,
                &ToPath::Error {
                    message: describe(&error),
                },
            ),
        }
    }

    fn try_edit(&mut self, target: &Target, edit: &Edit) -> Result<()> {
        let text = read(&target.file)?;
        if self.seen.as_ref() != Some(&text) {
            bail!(CHANGED_SINCE_READ);
        }
        let route = find_route(&text, &target.file, &target.name, self.dialect)?;
        let edits = edit::edit(&text, self.dialect, &route, edit)?;
        let updated = edit::apply_edits(&text, &edits);
        self.record(&target.file, text, updated)
    }

    fn edit(&mut self, out: &mut Vec<String>, edit: &Edit) {
        let Some(target) = self.target.clone() else {
            return;
        };
        let error = self
            .try_edit(&target, edit)
            .err()
            .map(|error| describe(&error));
        self.sync(out, error);
        self.history(out);
    }

    fn try_create(&mut self, file: &Path, name: &str) -> Result<PathBuf> {
        let file = self.resolve(file)?;
        let text = read(&file)?;
        let route = NewRoute {
            name: name.to_owned(),
            ..NewRoute::default()
        };
        let edits = create::create(&text, &file, self.dialect, &route)?;
        let updated = edit::apply_edits(&text, &edits);
        self.record(&file, text, updated)?;
        Ok(file)
    }

    fn create(&mut self, out: &mut Vec<String>, file: &Path, name: &str) {
        match self.try_create(file, name) {
            Ok(file) => {
                self.target = Some(Target {
                    file,
                    name: name.trim().to_owned(),
                });
                self.sync(out, None);
                self.list(out, true);
            }
            Err(error) => Self::send(
                out,
                &ToPath::Error {
                    message: describe(&error),
                },
            ),
        }
        self.history(out);
    }

    fn try_step(&mut self, step: Step) -> Result<Option<PathBuf>> {
        let (from, to) = match step {
            Step::Undo => (&mut self.undo, &mut self.redo),
            Step::Redo => (&mut self.redo, &mut self.undo),
        };
        let Some(change) = from.pop() else {
            return Ok(None);
        };
        let (expected, replacement) = match step {
            Step::Undo => (&change.after, &change.before),
            Step::Redo => (&change.before, &change.after),
        };
        if read(&change.file).ok().as_ref() != Some(expected) {
            from.clear();
            to.clear();
            bail!(CHANGED_SINCE_EDIT);
        }
        if let Err(error) = write(&change.file, replacement) {
            from.push(change);
            return Err(error);
        }
        let file = change.file.clone();
        to.push(change);
        Ok(Some(file))
    }

    fn step(&mut self, out: &mut Vec<String>, step: Step) {
        let target = self.target.as_ref().map(|target| target.file.clone());
        match self.try_step(step) {
            Ok(Some(file)) => {
                if target.as_ref() == Some(&file) {
                    self.sync(out, None);
                }
                self.list(out, true);
            }
            Ok(None) => {}
            Err(error) => Self::send(
                out,
                &ToPath::Error {
                    message: describe(&error),
                },
            ),
        }
        self.history(out);
    }
}
