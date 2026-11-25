/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use bromine_project::create::{self, FileKind};
use bromine_project::project::Report;
use bromine_project::template::KERNEL;
use bromine_project::{ApplyOptions, Project, Query, Template, archive, version};
use serde::Serialize;
use serde_json::{Map, Value};

use crate::args::TemplateOptions;
use crate::cli::*;
use crate::conductor::{ApplyRequest, Conductor, NewProject, Sources};
use crate::make;
use crate::output::{Output, table};

const ZIP_EXTENSION: &str = "zip";
const CLEAN: &str = "clean";

pub fn run(command: ConductorCommand, options: TemplateOptions, out: &Output) -> Result<()> {
    let mut conductor = Conductor::open(out)?;
    match command {
        ConductorCommand::Fetch(args) => fetch(&mut conductor, args, options),
        ConductorCommand::Apply(args) => apply(&mut conductor, args, options),
        ConductorCommand::Install(args) => install(&mut conductor, args, options),
        ConductorCommand::Upgrade(args) => upgrade(&mut conductor, args, options),
        ConductorCommand::Uninstall(args) => uninstall(args, options, out),
        ConductorCommand::NewProject(args) => new_project(&mut conductor, args, out),
        ConductorCommand::QueryTemplates(args) => query_templates(&conductor, args, options, out),
        ConductorCommand::InfoProject(args) => info_project(&conductor, args, out),
        ConductorCommand::AddDepot(args) => {
            conductor.add_depot(&args.name, &args.url)?;
            out.info(&format!("Added depot {} from {}", args.name, args.url));
            Ok(())
        }
        ConductorCommand::RemoveDepot(args) => {
            conductor.remove_depot(&args.name)?;
            out.info(&format!("Removed depot {}", args.name));
            Ok(())
        }
        ConductorCommand::QueryDepots(args) => query_depots(&conductor, args, out),
        ConductorCommand::Reset(args) => reset(&mut conductor, args, out),
        ConductorCommand::CreateTemplate(args) => create_template(args, options, out),
        ConductorCommand::PurgeTemplate(args) => purge_template(&mut conductor, args, options, out),
    }
}

fn fetch(conductor: &mut Conductor, args: FetchArgs, options: TemplateOptions) -> Result<()> {
    let path = PathBuf::from(&args.query);
    let location = options.get("location").map(PathBuf::from);
    if let Some(path) = location.or_else(|| path.exists().then_some(path)) {
        conductor.fetch_path(&path)?;
        return Ok(());
    }
    let query = Query::parse(Some(&args.query), options)?;
    let sources = Sources {
        offline: false,
        ..Sources::ALL
    };
    let candidate = conductor
        .resolve(&query, None, sources)
        .with_context(|| format!("no template matches {query}"))?;
    conductor.fetch(candidate)?;
    Ok(())
}

fn apply_options(
    force_user: bool,
    force_system: bool,
    remove_empty: &RemoveEmptyDirsArgs,
) -> ApplyOptions {
    ApplyOptions {
        force_system,
        force_user,
        remove_empty_directories: remove_empty.value(),
    }
}

fn apply(conductor: &mut Conductor, args: ApplyArgs, options: TemplateOptions) -> Result<()> {
    let mut project = Project::open(&args.project.project)?;
    let request = ApplyRequest {
        install: !args.no_install,
        upgrade: !args.no_upgrade,
        downgrade: true,
        download: !args.no_download,
        force_apply: args.force_apply,
        force_refresh: false,
        options: apply_options(args.upgrade_user_files, args.force, &args.remove_empty_dirs),
    };
    conductor.apply(
        &mut project,
        Query::parse(Some(&args.query), options)?,
        request,
    )
}

fn install(conductor: &mut Conductor, args: InstallArgs, options: TemplateOptions) -> Result<()> {
    let mut project = Project::open(&args.project.project)?;
    let request = ApplyRequest {
        install: true,
        upgrade: args.upgrade,
        downgrade: true,
        download: !args.no_download,
        force_apply: args.force.force_apply,
        force_refresh: false,
        options: apply_options(
            args.force.force_user,
            args.force.force_system,
            &args.remove_empty_dirs,
        ),
    };
    conductor.apply(
        &mut project,
        Query::parse(Some(&args.query), options)?,
        request,
    )
}

fn upgrade(conductor: &mut Conductor, args: UpgradeArgs, options: TemplateOptions) -> Result<()> {
    let mut project = Project::open(&args.project.project)?;
    let request = ApplyRequest {
        install: args.install,
        upgrade: true,
        downgrade: true,
        download: !args.no_download,
        force_apply: args.force.force_apply,
        force_refresh: false,
        options: apply_options(
            args.force.force_user,
            args.force.force_system,
            &args.remove_empty_dirs,
        ),
    };
    if let Some(query) = args.query.as_deref() {
        return conductor.apply(&mut project, Query::parse(Some(query), options)?, request);
    }
    let mut names: Vec<String> = project.templates().map(|t| t.name.clone()).collect();
    names.sort_by_key(|name| name != KERNEL);
    for name in names {
        conductor.out().info(&format!("Upgrading {name}"));
        conductor.apply(&mut project, Query::named(&name), request)?;
    }
    Ok(())
}

fn uninstall(args: UninstallArgs, options: TemplateOptions, out: &Output) -> Result<()> {
    let mut project = Project::open(&args.project.project)?;
    let query = Query::parse(args.query.as_deref(), options)?;
    let names: Vec<String> = project
        .installed_matching(&query)
        .into_iter()
        .map(|t| t.name.clone())
        .collect();
    if names.is_empty() {
        out.info(&format!("{query} is not installed"));
        return Ok(());
    }
    for name in names {
        out.info(&format!("Uninstalling {name}"));
        project.remove(&name, args.remove_user, args.remove_empty_dirs.value())?;
    }
    if !args.no_make_clean {
        make::run(project.directory(), &[CLEAN], out)?;
    }
    Ok(())
}

fn new_project(conductor: &mut Conductor, args: NewProjectArgs, out: &Output) -> Result<()> {
    let default_libraries = !args.no_default_libs;
    let request = NewProject {
        path: args.path,
        target: args.target,
        version: args.version,
        default_libraries,
        request: ApplyRequest {
            install: true,
            upgrade: true,
            downgrade: true,
            download: true,
            force_apply: false,
            force_refresh: args.force_refresh,
            options: ApplyOptions {
                force_system: args.force_system,
                force_user: args.force_user,
                remove_empty_directories: false,
            },
        },
    };
    let project = conductor.new_project(request)?;
    out.info("Created a new project:");
    print_report(&project.report(), BTreeMap::new(), out);
    if (!args.no_compile_after || args.build_cache) && default_libraries {
        out.info("Building the project");
        make::run(project.directory(), &[], out)?;
    }
    Ok(())
}

#[derive(Serialize)]
struct TemplateRow {
    name: String,
    version: String,
    #[serde(skip)]
    parsed: semver::Version,
    location: String,
    target: Option<String>,
    local: bool,
}

fn query_templates(
    conductor: &Conductor,
    args: QueryTemplatesArgs,
    options: TemplateOptions,
    out: &Output,
) -> Result<()> {
    if let Some(project) = args.project.as_deref() {
        Project::open(project)?;
    }
    let query = Query::parse(args.query.as_deref(), options)?;
    let sources = Sources {
        offline: !args.no_offline,
        online: !args.no_online,
        force_refresh: args.force_refresh,
    };
    let mut rows: Vec<TemplateRow> = Vec::new();
    for candidate in conductor.candidates(&query, None, sources) {
        let template = candidate.template;
        let location = template.origin().unwrap_or_default().to_owned();
        match rows.iter_mut().find(|r| {
            r.name == template.name && r.version == template.version && r.location == location
        }) {
            Some(row) => row.local |= candidate.local,
            None => rows.push(TemplateRow {
                name: template.name.clone(),
                version: template.version.clone(),
                parsed: template.parsed_version(),
                location,
                target: template.target.clone(),
                local: candidate.local,
            }),
        }
    }
    rows.sort_by(|a, b| {
        b.name
            .cmp(&a.name)
            .then_with(|| version::newest(&b.parsed, &a.parsed))
            .then(b.local.cmp(&a.local))
    });
    let limit = usize::try_from(args.limit).unwrap_or(DEFAULT_TEMPLATE_LIMIT);
    let mut shown: BTreeMap<(String, Option<String>), usize> = BTreeMap::new();
    rows.retain(|row| {
        let count = shown
            .entry((row.name.clone(), row.target.clone()))
            .or_default();
        *count += 1;
        *count <= limit
    });

    out.result("template-query", &rows, || {
        let cells: Vec<Vec<String>> = rows
            .iter()
            .map(|r| {
                let local = if r.local { "yes" } else { "" };
                vec![
                    r.name.clone(),
                    r.version.clone(),
                    r.location.clone(),
                    r.target.clone().unwrap_or_default(),
                    local.to_owned(),
                ]
            })
            .collect();
        table(&["Name", "Version", "Origin", "Target", "Cached"], &cells)
    });
    Ok(())
}

fn info_project(conductor: &Conductor, args: InfoProjectArgs, out: &Output) -> Result<()> {
    let project = Project::open(&args.project.project)?;
    let mut upgrades = BTreeMap::new();
    if args.ls_upgrades && !args.no_ls_upgrades {
        for template in project.templates() {
            let installed = template.parsed_version();
            let query = Query::named(&template.name).with_target(project.target());
            let mut versions: Vec<_> = conductor
                .candidates(&query, None, Sources::ALL)
                .into_iter()
                .map(|c| c.template.parsed_version())
                .filter(|v| version::newest(v, &installed) == Ordering::Greater)
                .collect();
            versions.sort_by(|a, b| version::newest(b, a));
            versions.dedup();
            upgrades.insert(
                template.name.clone(),
                versions.iter().map(ToString::to_string).collect::<Vec<_>>(),
            );
        }
    }
    print_report(&project.report(), upgrades, out);
    Ok(())
}

fn print_report(report: &Report, upgrades: BTreeMap<String, Vec<String>>, out: &Output) {
    let mut project = serde_json::to_value(report).unwrap_or_default();
    if let Some(Value::Array(templates)) = project.get_mut("templates") {
        for template in templates.iter_mut().filter_map(Value::as_object_mut) {
            let name = template
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            if let Some(versions) = upgrades.get(&name) {
                template.insert("upgrades".to_owned(), versions.clone().into());
            }
        }
    }
    let data = serde_json::json!({ "project": project });
    out.result("project-report", &data, || {
        let header = format!(
            "Project for {} at {} ({})\n",
            report.target,
            report.location.display(),
            report.name
        );
        let rows: Vec<Vec<String>> = report
            .templates
            .iter()
            .map(|t| {
                let mut row = vec![
                    t.name.clone(),
                    t.version.clone(),
                    t.origin.clone().unwrap_or_default(),
                ];
                if !upgrades.is_empty() {
                    row.push(
                        upgrades
                            .get(&t.name)
                            .map(|v| v.join(", "))
                            .unwrap_or_default(),
                    );
                }
                row
            })
            .collect();
        let headers: &[&str] = if upgrades.is_empty() {
            &["Name", "Version", "Origin"]
        } else {
            &["Name", "Version", "Origin", "Upgrades"]
        };
        header + &table(headers, &rows)
    });
}

fn query_depots(conductor: &Conductor, args: QueryDepotsArgs, out: &Output) -> Result<()> {
    let depots: Map<String, Value> = conductor
        .depots()
        .map(|(name, url)| (name.clone(), url.clone().into()))
        .collect();
    out.result("depots", &depots, || {
        let lines: Vec<String> = depots
            .iter()
            .map(|(name, url)| {
                if args.url {
                    format!("{name} -- {}", url.as_str().unwrap_or_default())
                } else {
                    name.clone()
                }
            })
            .collect();
        lines.join("\n")
    });
    Ok(())
}

fn reset(conductor: &mut Conductor, args: ResetArgs, out: &Output) -> Result<()> {
    let question = "This removes every depot and cached template; new projects need an internet connection afterwards. Continue?";
    if !args.force && !out.confirm(question, false) {
        out.info("Nothing was reset");
        return Ok(());
    }
    conductor.reset()?;
    out.info("Reset depots and cached templates");
    Ok(())
}

fn create_template(args: CreateTemplateArgs, options: TemplateOptions, out: &Output) -> Result<()> {
    let project = Project::find(&args.path)
        .filter(|file| file.parent() == std::path::absolute(&args.path).ok().as_deref())
        .map(|file| Project::load(&file))
        .transpose()?;
    let root = match &project {
        Some(project) => project.directory().to_path_buf(),
        None => std::path::absolute(&args.path)?,
    };
    let destination = args.destination.clone().unwrap_or_else(|| {
        if root.is_dir() {
            root.clone()
        } else {
            root.parent().map(Path::to_path_buf).unwrap_or_default()
        }
    });
    let metadata: Map<String, Value> = options
        .into_iter()
        .map(|(k, v)| (k, Value::String(v)))
        .collect();
    let plan = create::plan(
        &root,
        project.as_ref(),
        create::Options {
            name: args.name,
            version: args.version,
            system: args.system_files,
            user: args.user_files,
            supported_kernels: args.supported_kernels,
            target: args.target,
            metadata,
        },
    )?;

    if args.no_zip {
        let file = if destination.is_dir() {
            destination.join(bromine_project::template::DESCRIPTOR)
        } else {
            destination
        };
        std::fs::write(&file, plan.template.descriptor()?)
            .with_context(|| format!("writing {}", file.display()))?;
        out.info(&format!("Wrote {}", file.display()));
        return Ok(());
    }

    let archive_path = if destination.is_dir() {
        destination.join(format!("{}.{ZIP_EXTENSION}", plan.template.identifier()))
    } else if destination.extension().is_some_and(|e| e == ZIP_EXTENSION) {
        destination
    } else {
        bail!(
            "{} must be a zip file or an existing directory",
            destination.display()
        );
    };
    for file in &plan.files {
        let kind = if file.kind == FileKind::User {
            "U"
        } else {
            "S"
        };
        let renamed = if file.source == file.archived {
            String::new()
        } else {
            format!(" -> {}", file.archived)
        };
        out.debug(&format!("{kind}: {}{renamed}", file.source));
    }
    let files: Vec<(String, String)> = plan
        .files
        .iter()
        .map(|f| (f.source.clone(), f.archived.clone()))
        .collect();
    archive::write(&archive_path, &plan.template, &root, &files)?;
    out.info(&format!("Created {}", archive_path.display()));
    Ok(())
}

fn purge_template(
    conductor: &mut Conductor,
    args: PurgeTemplateArgs,
    options: TemplateOptions,
    out: &Output,
) -> Result<()> {
    if args.query.is_none() && !out.confirm("Remove every cached template?", false) {
        bail!("nothing was removed");
    }
    let query = Query::parse(args.query.as_deref(), options)?;
    let templates: Vec<Template> = conductor
        .candidates(&query, None, Sources::LOCAL)
        .into_iter()
        .map(|c| c.template)
        .collect();
    if templates.is_empty() {
        out.info(&format!("No cached template matches {query}"));
        return Ok(());
    }
    let names: Vec<String> = templates.iter().map(Template::identifier).collect();
    out.info(&format!("Removing {}", names.join(", ")));
    if templates.len() > 1 && !args.force && !out.confirm("Remove all of these templates?", false) {
        bail!("nothing was removed");
    }
    for template in &templates {
        conductor.purge(template)?;
    }
    Ok(())
}
