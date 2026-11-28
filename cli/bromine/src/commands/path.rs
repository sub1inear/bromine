/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::path::PathBuf;

use anyhow::Result;
use bromine_path::{BROMINE, discover};
use serde::Serialize;

use crate::cli::{PathCommand, PathListArgs};
use crate::output::{Output, table};

const LIST_KIND: &str = "path-list";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RouteSummary {
    name: String,
    file: PathBuf,
    line: usize,
    segments: usize,
    read_only: usize,
}

pub fn run(command: PathCommand, out: &Output) -> Result<()> {
    match command {
        PathCommand::List(args) => list(args, out),
    }
}

fn list(args: PathListArgs, out: &Output) -> Result<()> {
    let project = std::path::absolute(&args.project.project)?;
    let routes = discover::routes(&project, &BROMINE)?;
    let summaries: Vec<RouteSummary> = routes
        .iter()
        .map(|route| RouteSummary {
            name: route.name.clone(),
            file: route.file.clone(),
            line: route.range.line,
            segments: route.segments().count(),
            read_only: route.segments().filter(|segment| !segment.editable).count(),
        })
        .collect();
    out.result(LIST_KIND, &summaries, || {
        if summaries.is_empty() {
            return "No routes found".to_owned();
        }
        let rows: Vec<Vec<String>> = summaries
            .iter()
            .map(|summary| {
                vec![
                    summary.name.clone(),
                    format!("{}:{}", summary.file.display(), summary.line),
                    summary.segments.to_string(),
                    summary.read_only.to_string(),
                ]
            })
            .collect();
        table(&["Route", "Location", "Segments", "Read-only"], &rows)
    });
    Ok(())
}
