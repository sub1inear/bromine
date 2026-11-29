/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use bromine_path::Dialect;
use bromine_path::host::{RouteEntry, Stamp, route_entries, stamps};
use bromine_path::model::Route;
use bromine_path::session::find_route;
use bromine_path::{discover, files};
use serde::{Deserialize, Serialize};

use crate::output::{LogRecord, Stream, TextOutput};

const LISTING_INTERVAL: Duration = Duration::from_secs(2);
const MAX_OVERLAYS: usize = 16;

#[derive(Debug, Deserialize)]
struct RouteKey {
    file: PathBuf,
    name: String,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum FromScope {
    Stop {
        #[serde(rename = "reason")]
        _reason: String,
    },
    WatchRoutes {
        routes: Vec<RouteKey>,
    },
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum ToScope {
    Session {
        source: Option<Source>,
        live: bool,
    },
    Records {
        records: Vec<LogRecord>,
    },
    Routes {
        routes: Vec<RouteEntry>,
    },
    Overlay {
        file: PathBuf,
        name: String,
        route: Option<Route>,
        error: Option<String>,
    },
    Error {
        message: String,
    },
}

struct Project {
    path: PathBuf,
    root: PathBuf,
    dialect: &'static Dialect,
    stamps: Option<Vec<Stamp>>,
    listed_at: Option<Instant>,
}

struct Watched {
    file: PathBuf,
    name: String,
    seen: Option<Option<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SourceKind {
    Usb,
    Radio,
    Sim,
}

#[derive(Debug, Clone, Serialize)]
struct Source {
    kind: SourceKind,
    name: String,
}

pub struct ScopeHost {
    project: Option<Project>,
    watched: Vec<Watched>,
    source: Option<Source>,
    output: TextOutput,
}

fn send_records(out: &mut Vec<String>, records: Vec<LogRecord>) {
    if !records.is_empty() {
        send(out, &ToScope::Records { records });
    }
}

fn describe(error: &anyhow::Error) -> String {
    format!("{error:#}")
}

fn send(out: &mut Vec<String>, message: &ToScope) {
    if let Ok(text) = serde_json::to_string(message) {
        out.push(text);
    }
}

impl Project {
    fn resolve(&self, file: &Path) -> Result<PathBuf> {
        let file = self.path.join(file);
        let canonical =
            files::canonical(&file).with_context(|| format!("cannot open {}", file.display()))?;
        if !canonical.starts_with(&self.root) || !discover::is_source(&canonical) {
            bail!("{} is not a source file in the project", file.display());
        }
        Ok(file)
    }

    fn list(&mut self, out: &mut Vec<String>, force: bool) {
        self.listed_at = Some(Instant::now());
        let current = stamps(&self.path);
        if !force && self.stamps.as_ref() == Some(&current) {
            return;
        }
        self.stamps = Some(current);
        match discover::listing(&self.path, self.dialect) {
            Ok(listing) => send(
                out,
                &ToScope::Routes {
                    routes: route_entries(&self.path, &listing),
                },
            ),
            Err(error) => send(
                out,
                &ToScope::Error {
                    message: describe(&error),
                },
            ),
        }
    }
}

impl ScopeHost {
    pub fn new(project: Option<&Path>, dialect: &'static Dialect) -> Result<Self> {
        let project = project
            .map(|project| -> Result<Project> {
                let path = std::path::absolute(project)?;
                let root = files::canonical(&path)
                    .with_context(|| format!("cannot open project {}", path.display()))?;
                Ok(Project {
                    path,
                    root,
                    dialect,
                    stamps: None,
                    listed_at: None,
                })
            })
            .transpose()?;
        Ok(Self {
            project,
            watched: Vec::new(),
            source: None,
            output: TextOutput::new(),
        })
    }

    pub fn set_source(&mut self, kind: SourceKind, name: &str) {
        self.source = Some(Source {
            kind,
            name: name.to_owned(),
        });
        self.output = TextOutput::new();
    }

    pub fn output(&mut self, stream: Stream, text: &str, at: Instant) -> Vec<String> {
        let mut out = Vec::new();
        send_records(&mut out, self.output.push(stream, text, at));
        out
    }

    pub fn end(&mut self, reason: &str) -> Vec<String> {
        let mut out = Vec::new();
        send_records(&mut out, self.output.flush());
        send_records(
            &mut out,
            self.output
                .push(Stream::Host, &format!("{reason}\n"), Instant::now()),
        );
        out
    }

    pub fn start(&mut self) -> Vec<String> {
        let mut out = Vec::new();
        send(
            &mut out,
            &ToScope::Session {
                source: self.source.clone(),
                live: self.source.is_some(),
            },
        );
        if let Some(project) = &mut self.project {
            project.list(&mut out, true);
        }
        out
    }

    pub fn receive(&mut self, text: &str) -> Vec<String> {
        let mut out = Vec::new();
        match serde_json::from_str::<FromScope>(text) {
            Ok(FromScope::Stop { .. }) => {}
            Ok(FromScope::WatchRoutes { routes }) => self.watch(&mut out, routes),
            Err(error) => send(
                &mut out,
                &ToScope::Error {
                    message: format!("unknown message: {error}"),
                },
            ),
        }
        out
    }

    pub fn poll(&mut self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(project) = &mut self.project
            && project
                .listed_at
                .is_none_or(|listed| listed.elapsed() >= LISTING_INTERVAL)
        {
            project.list(&mut out, false);
        }
        self.refresh(&mut out);
        send_records(&mut out, self.output.flush());
        out
    }

    fn watch(&mut self, out: &mut Vec<String>, routes: Vec<RouteKey>) {
        let Some(project) = &self.project else {
            if !routes.is_empty() {
                send(
                    out,
                    &ToScope::Error {
                        message: "routes need a project".to_owned(),
                    },
                );
            }
            return;
        };
        let mut watched = Vec::new();
        for key in routes.into_iter().take(MAX_OVERLAYS) {
            match project.resolve(&key.file) {
                Ok(file) => {
                    let seen = self
                        .watched
                        .iter_mut()
                        .find(|old| old.file == file && old.name == key.name)
                        .and_then(|old| old.seen.take());
                    watched.push(Watched {
                        file,
                        name: key.name,
                        seen,
                    });
                }
                Err(error) => send(
                    out,
                    &ToScope::Overlay {
                        file: key.file,
                        name: key.name,
                        route: None,
                        error: Some(describe(&error)),
                    },
                ),
            }
        }
        self.watched = watched;
        self.refresh(out);
    }

    fn refresh(&mut self, out: &mut Vec<String>) {
        let Some(project) = &self.project else {
            return;
        };
        for watched in &mut self.watched {
            let text = fs::read_to_string(&watched.file).ok();
            if watched.seen.as_ref() == Some(&text) {
                continue;
            }
            let (route, error) = match &text {
                Some(text) => match find_route(text, &watched.file, &watched.name, project.dialect)
                {
                    Ok(route) => (Some(route), None),
                    Err(error) => (None, Some(describe(&error))),
                },
                None => (
                    None,
                    Some(format!("cannot read {}", watched.file.display())),
                ),
            };
            watched.seen = Some(text);
            send(
                out,
                &ToScope::Overlay {
                    file: watched.file.clone(),
                    name: watched.name.clone(),
                    route,
                    error,
                },
            );
        }
    }
}
