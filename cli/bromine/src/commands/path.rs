/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use bromine_path::model::Target;
use bromine_path::{BROMINE, Item, Route, discover, session};
use serde::Serialize;

use crate::cli::{PathCommand, PathListArgs, PathServeArgs, PathShowArgs};
use crate::output::{Output, table};

const LIST_KIND: &str = "path-list";
const SHOW_KIND: &str = "path-show";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RouteSummary {
    name: String,
    file: PathBuf,
    line: usize,
    segments: usize,
    read_only: usize,
}

#[derive(Serialize)]
struct RouteListing<'a> {
    routes: &'a [RouteSummary],
    files: Vec<PathBuf>,
}

pub fn run(command: PathCommand, out: &Output) -> Result<()> {
    match command {
        PathCommand::List(args) => list(args, out),
        PathCommand::Show(args) => show(args, out),
        PathCommand::Serve(args) => serve(args),
    }
}

fn serve(args: PathServeArgs) -> Result<()> {
    if !args.stdio {
        bail!("only --stdio is supported so far");
    }
    let mut stdout = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        writeln!(stdout, "{}", session::respond(&line, &BROMINE))?;
        stdout.flush()?;
    }
    Ok(())
}

fn describe_target(target: Option<&Target>) -> String {
    match target {
        Some(Target::Point { x, y }) => format!("({:.1} in, {:.1} in)", x.inches, y.inches),
        Some(Target::Pose { x, y, heading }) => format!(
            "({:.1} in, {:.1} in, {:.1} deg)",
            x.inches, y.inches, heading.degrees
        ),
        Some(Target::Angle { angle }) => format!("{:.1} deg", angle.degrees),
        None => "(computed)".to_owned(),
    }
}

fn show(args: PathShowArgs, out: &Output) -> Result<()> {
    let project = std::path::absolute(&args.project.project)?;
    let routes: Vec<Route> = discover::routes(&project, &BROMINE)?
        .into_iter()
        .filter(|route| route.name == args.route)
        .collect();
    let route = match routes.as_slice() {
        [route] => route,
        [] => bail!("no route named {}", args.route),
        _ => bail!(
            "{} is defined in more than one place: {}",
            args.route,
            routes
                .iter()
                .map(|route| format!("{}:{}", route.file.display(), route.range.line))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    out.result(SHOW_KIND, route, || {
        let mut lines = vec![format!(
            "{} ({}:{})",
            route.name,
            route.file.display(),
            route.range.line
        )];
        let mut index = 0;
        for item in &route.items {
            match item {
                Item::Segment(segment) => {
                    let lock = if segment.editable { "" } else { " (read-only)" };
                    lines.push(format!(
                        "{index:>3}  {} {}{lock}",
                        segment.function,
                        describe_target(segment.target.as_ref())
                    ));
                    index += 1;
                }
                Item::Marker(marker) => {
                    let text = marker.text.lines().next().unwrap_or_default();
                    lines.push(format!("     | {text}"));
                }
            }
        }
        lines.join("\n")
    });
    Ok(())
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
    let files = discover::sources(&project)?
        .into_iter()
        .filter(|file| discover::is_implementation(file))
        .map(|file| {
            file.strip_prefix(&project)
                .map(Path::to_path_buf)
                .unwrap_or(file)
        })
        .collect();
    let listing = RouteListing {
        routes: &summaries,
        files,
    };
    out.result(LIST_KIND, &listing, || {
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
