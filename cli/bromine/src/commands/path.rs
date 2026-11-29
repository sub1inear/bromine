/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::io::{self, BufRead, Write};
use std::path::Path;

use anyhow::{Result, bail};
use bromine_path::model::Target;
use bromine_path::{Dialect, Item, Route, dialect, discover, session};
use bromine_project::Project;

use crate::cli::{DialectArg, PathCommand, PathListArgs, PathServeArgs, PathShowArgs};
use crate::output::{Output, table};

const LIST_KIND: &str = "path-list";
const SHOW_KIND: &str = "path-show";

pub fn run(command: PathCommand, out: &Output) -> Result<()> {
    match command {
        PathCommand::List(args) => list(args, out),
        PathCommand::Show(args) => show(args, out),
        PathCommand::Serve(args) => serve(args),
    }
}

pub fn route_dialect(choice: &DialectArg, start: &Path) -> &'static Dialect {
    choice
        .dialect
        .as_deref()
        .and_then(dialect::named)
        .unwrap_or_else(|| match Project::open(start) {
            Ok(project) => dialect::for_templates(|name| project.template(name).is_some()),
            Err(_) => &dialect::BROMINE,
        })
}

fn serve(args: PathServeArgs) -> Result<()> {
    if !args.stdio {
        bail!("only --stdio is supported; bromine ui path serves the browser");
    }
    let dialect_for = |file: &Path| route_dialect(&args.dialect, file);
    let mut stdout = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        writeln!(stdout, "{}", session::respond(&line, &dialect_for))?;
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
        Some(Target::Distance { distance }) => format!("{:.1} in", distance.inches),
        None => "(computed)".to_owned(),
    }
}

fn show(args: PathShowArgs, out: &Output) -> Result<()> {
    let project = std::path::absolute(&args.project.project)?;
    let routes: Vec<Route> = discover::routes(&project, route_dialect(&args.dialect, &project))?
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
    let listing = discover::listing(&project, route_dialect(&args.dialect, &project))?;
    out.result(LIST_KIND, &listing, || {
        if listing.routes.is_empty() {
            return "No routes found".to_owned();
        }
        let rows: Vec<Vec<String>> = listing
            .routes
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
