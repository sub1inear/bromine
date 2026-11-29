/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::fs;
use std::io::{self, BufRead, Write};
use std::path::Path;

use anyhow::{Context, Result, bail};
use bromine_path::discover::Listing;
use bromine_path::edit::{self, Edit};
use bromine_path::host::{self, ExportTarget};
use bromine_path::model::Target;
use bromine_path::{Dialect, Item, Route, dialect, discover, export, session};
use bromine_project::Project;
use serde::Serialize;

use crate::cli::{
    DialectArg, PathCommand, PathExportArgs, PathImportArgs, PathListArgs, PathServeArgs,
    PathShowArgs,
};
use crate::output::{Output, table};

const INCLUDE_DIR: &str = "include";
const LIST_KIND: &str = "path-list";
const SHOW_KIND: &str = "path-show";
const EXPORT_KIND: &str = "path-export";
const IMPORT_KIND: &str = "path-import";

#[derive(Serialize)]
struct ListResult {
    #[serde(flatten)]
    listing: Listing,
    exports: Vec<ExportTarget>,
}

pub fn run(command: PathCommand, out: &Output) -> Result<()> {
    match command {
        PathCommand::List(args) => list(args, out),
        PathCommand::Show(args) => show(args, out),
        PathCommand::Serve(args) => serve(args),
        PathCommand::Export(args) => export(args, out),
        PathCommand::Import(args) => import(args, out),
    }
}

pub fn route_dialect(choice: &DialectArg, start: &Path) -> &'static Dialect {
    choice
        .dialect
        .as_deref()
        .and_then(dialect::named)
        .unwrap_or_else(|| match Project::open(start) {
            Ok(project) => dialect::for_project(
                |name| project.template(name).is_some(),
                |headers| project.directory().join(INCLUDE_DIR).join(headers).is_dir(),
            ),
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

fn unique_route(project: &Path, dialect: &'static Dialect, name: &str) -> Result<Route> {
    let mut routes: Vec<Route> = discover::routes(project, dialect)?
        .into_iter()
        .filter(|route| route.name == name)
        .collect();
    match routes.len() {
        1 => Ok(routes.remove(0)),
        0 => bail!("no route named {name}"),
        _ => bail!(
            "{name} is defined in more than one place: {}",
            routes
                .iter()
                .map(|route| format!("{}:{}", route.file.display(), route.range.line))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

fn export(args: PathExportArgs, out: &Output) -> Result<()> {
    let project = std::path::absolute(&args.project.project)?;
    let route = unique_route(
        &project,
        route_dialect(&args.dialect, &project),
        &args.route,
    )?;
    let file = project.join(&route.file);
    let text = fs::read_to_string(&file).with_context(|| format!("reading {}", file.display()))?;
    let output = export::Output::resolve(&args.to, &std::env::current_dir()?)?;
    let exported = export::export(&text, &route, &output);
    if !exported.unconverted.is_empty() {
        let (noun, verb) = if exported.unconverted.len() == 1 {
            ("segment", "is")
        } else {
            ("segments", "are")
        };
        out.warn(&format!(
            "{} has no matching call, so {noun} {} {verb} copied unchanged",
            args.to,
            exported
                .unconverted
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    out.result(EXPORT_KIND, &exported, || exported.code.clone());
    Ok(())
}

#[derive(Serialize)]
struct ImportResult {
    route: String,
    file: std::path::PathBuf,
    added: usize,
}

fn import(args: PathImportArgs, out: &Output) -> Result<()> {
    let data = fs::read_to_string(&args.file)
        .with_context(|| format!("reading {}", args.file.display()))?;
    let project = std::path::absolute(&args.project.project)?;
    let dialect = route_dialect(&args.dialect, &project);
    let route = unique_route(&project, dialect, &args.into)?;
    let file = project.join(&route.file);
    let text = fs::read_to_string(&file).with_context(|| format!("reading {}", file.display()))?;
    let edits = edit::edit(
        &text,
        dialect,
        &route,
        &Edit::Import {
            data,
            path: args.path,
        },
    )?;
    let updated = edit::apply_edits(&text, &edits);
    let before = route.segments().count();
    let after = session::find_route(&updated, &file, &route.name, dialect)?
        .segments()
        .count();
    fs::write(&file, &updated).with_context(|| format!("writing {}", file.display()))?;
    let result = ImportResult {
        route: route.name,
        file: route.file,
        added: after.saturating_sub(before),
    };
    out.result(IMPORT_KIND, &result, || {
        let noun = if result.added == 1 {
            "segment"
        } else {
            "segments"
        };
        format!(
            "Added {} {noun} to {} ({})",
            result.added,
            result.route,
            result.file.display()
        )
    });
    Ok(())
}

fn show(args: PathShowArgs, out: &Output) -> Result<()> {
    let project = std::path::absolute(&args.project.project)?;
    let route = unique_route(
        &project,
        route_dialect(&args.dialect, &project),
        &args.route,
    )?;
    let route = &route;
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
    let result = ListResult {
        exports: host::export_targets(&project, &listing.templates),
        listing,
    };
    out.result(LIST_KIND, &result, || {
        let listing = &result.listing;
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
