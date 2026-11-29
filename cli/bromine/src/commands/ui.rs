/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::path::PathBuf;
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};
use serde::Serialize;

use super::path;
use crate::cli::{UiApp, UiArgs};
use crate::locations::Locations;
use crate::output::Output;
use crate::ui_bundle;
use crate::ui_server::UiServer;
use crate::ui_state::UiStateStore;

const UI_KIND: &str = "ui";

#[derive(Serialize)]
struct Serving {
    app: &'static str,
    url: String,
    port: u16,
    project: PathBuf,
}

pub fn ui(args: UiArgs, out: &Output) -> Result<()> {
    let project = std::path::absolute(&args.project.project)?;
    if !project.exists() {
        bail!("cannot open project {}", project.display());
    }
    let locations = Locations::new()?;
    let root = match args.ui_dir {
        Some(directory) => Some(directory),
        None if ui_bundle::is_pinned() => Some(ui_bundle::ensure(&locations, out)?),
        None => {
            out.warn("this build has no pinned UI bundle; pass --ui-dir to serve a local build");
            None
        }
    };
    let dialect = path::route_dialect(&args.dialect, &project);
    let state = UiStateStore::new(&locations.ui_state(), &project);
    let server = UiServer::bind(root, project.clone(), dialect, state, out.clone())?;
    let app = app_name(args.app);
    let serving = Serving {
        app,
        url: server.url(app),
        port: server.port(),
        project,
    };
    out.result(UI_KIND, &serving, || {
        format!("Serving at {}\nPress Ctrl+C to stop.", serving.url)
    });
    if !args.no_open {
        if let Err(error) = open_browser(&serving.url) {
            out.warn(&format!("could not open a browser: {error:#}"));
        }
    }
    server.serve()
}

fn app_name(app: UiApp) -> &'static str {
    match app {
        UiApp::Path => "path",
        UiApp::Scope => "scope",
    }
}

fn open_browser(url: &str) -> Result<()> {
    let mut command = browser_command(url);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("cannot start the browser")?;
    Ok(())
}

#[cfg(windows)]
fn browser_command(url: &str) -> Command {
    let mut command = Command::new("rundll32");
    command.args(["url.dll,FileProtocolHandler", url]);
    command
}

#[cfg(target_os = "macos")]
fn browser_command(url: &str) -> Command {
    let mut command = Command::new("open");
    command.arg(url);
    command
}

#[cfg(not(any(windows, target_os = "macos")))]
fn browser_command(url: &str) -> Command {
    let mut command = Command::new("xdg-open");
    command.arg(url);
    command
}
