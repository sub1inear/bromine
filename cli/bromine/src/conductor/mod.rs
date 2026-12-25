/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

mod import;
mod remote;
mod state;

use std::cell::OnceCell;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use bromine_project::template::{DESCRIPTOR, KERNEL};
use bromine_project::{Action, ApplyOptions, Project, Query, Spec, Template, archive, version};
use semver::Version;

use crate::locations::Locations;
use crate::output::Output;
use remote::Remote;
use state::{BROMINE_MAINLINE, State};

const LOCAL_ORIGIN: &str = "local";
const LIBLVGL: &str = "liblvgl";
const LATEST: &str = "latest";
const ANY_VERSION: &str = ">=0";
const PROS_3: u64 = 3;
const PROS_4: u64 = 4;
const APPLY_KIND: &str = "apply";
const DEFAULT_LIBRARIES: [(u64, &str, &[&str]); 2] =
    [(PROS_4, "v5", &[LIBLVGL]), (PROS_3, "v5", &["okapilib"])];

#[derive(Clone, Copy, Debug)]
pub struct Sources {
    pub offline: bool,
    pub online: bool,
    pub force_refresh: bool,
}

impl Sources {
    pub const LOCAL: Self = Self {
        offline: true,
        online: false,
        force_refresh: false,
    };
    pub const ALL: Self = Self {
        offline: true,
        online: true,
        force_refresh: false,
    };
}

#[derive(Clone, Debug)]
pub struct Candidate {
    pub template: Template,
    pub local: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct ApplyRequest {
    pub install: bool,
    pub upgrade: bool,
    pub downgrade: bool,
    pub download: bool,
    pub force_apply: bool,
    pub force_refresh: bool,
    pub options: ApplyOptions,
}

impl ApplyRequest {
    fn allows(&self, action: Action) -> bool {
        match action {
            Action::Installable => self.install,
            Action::Upgradable => self.upgrade,
            Action::Downgradable => self.downgrade,
            Action::NotApplicable | Action::AlreadyInstalled => false,
        }
    }

    fn install_only(self) -> Self {
        Self {
            install: true,
            upgrade: false,
            downgrade: false,
            force_apply: false,
            ..self
        }
    }
}

#[derive(Debug)]
pub struct NewProject {
    pub path: PathBuf,
    pub target: String,
    pub version: String,
    pub default_libraries: bool,
    pub request: ApplyRequest,
}

pub struct Conductor<'a> {
    locations: Locations,
    state: State,
    remote: Remote<'a>,
    remote_templates: OnceCell<Vec<Template>>,
    out: &'a Output,
}

impl<'a> Conductor<'a> {
    pub fn open(out: &'a Output) -> Result<Self> {
        let locations = Locations::new()?;
        let state = State::load(&locations.state_file())?.unwrap_or_default();
        let remote = Remote::new(&locations.depot_cache(), out);
        let mut conductor = Self {
            locations,
            state,
            remote,
            remote_templates: OnceCell::new(),
            out,
        };
        if !conductor.state.imported_pros_cli {
            conductor.import_pros_cli()?;
        }
        if !conductor.state.added_library_depots {
            conductor.state.add_library_depots();
            conductor.save()?;
        }
        Ok(conductor)
    }

    fn import_pros_cli(&mut self) -> Result<()> {
        if let Some(file) = Locations::pros_cli_conductor() {
            match import::import(&file, &mut self.state) {
                Ok(imported) if imported.depots + imported.templates > 0 => {
                    self.out.info(&format!(
                        "Imported from the PROS CLI: depots: {}, cached templates: {}",
                        imported.depots, imported.templates
                    ))
                }
                Ok(_) => {}
                Err(error) => self
                    .out
                    .warn(&format!("could not read the PROS CLI settings: {error:#}")),
            }
        }
        self.state.imported_pros_cli = true;
        self.save()
    }

    pub fn out(&self) -> &'a Output {
        self.out
    }

    fn save(&self) -> Result<()> {
        self.state.save(&self.locations.state_file())
    }

    pub fn depots(&self) -> impl Iterator<Item = (&String, &String)> {
        self.state.depots.iter()
    }

    pub fn add_depot(&mut self, name: &str, url: &str) -> Result<()> {
        self.state.depots.insert(name.to_owned(), url.to_owned());
        self.save()
    }

    pub fn check_depot(&self, name: &str, url: &str) -> Result<usize> {
        Ok(self.remote.refresh(name, url)?.len())
    }

    pub fn remove_depot(&mut self, name: &str) -> Result<()> {
        if self.state.depots.remove(name).is_none() {
            bail!("there is no depot named {name}");
        }
        self.save()
    }

    pub fn reset(&mut self) -> Result<()> {
        let templates = self.locations.templates();
        if templates.is_dir() {
            fs::remove_dir_all(&templates)
                .with_context(|| format!("removing {}", templates.display()))?;
        }
        self.remote.clear()?;
        self.state = State {
            imported_pros_cli: true,
            ..State::default()
        };
        self.state.add_library_depots();
        self.save()
    }

    fn remote_templates(&self, force_refresh: bool) -> &[Template] {
        self.remote_templates.get_or_init(|| {
            let mut templates = Vec::new();
            for (name, url) in &self.state.depots {
                match self.remote.templates(name, url, force_refresh) {
                    Ok(found) => templates.extend(found),
                    Err(error) => self
                        .out
                        .warn(&format!("could not read depot {name}: {error:#}")),
                }
            }
            templates
        })
    }

    pub fn candidates(
        &self,
        query: &Query,
        kernel: Option<&Version>,
        sources: Sources,
    ) -> Vec<Candidate> {
        let matching = |templates: &[Template], local| {
            templates
                .iter()
                .filter(|t| t.satisfies(query, kernel))
                .map(|t| Candidate {
                    template: t.clone(),
                    local,
                })
                .collect::<Vec<_>>()
        };
        let mut found = Vec::new();
        if sources.offline {
            found.extend(matching(&self.state.templates, true));
        }
        if sources.online {
            found.extend(matching(
                self.remote_templates(sources.force_refresh),
                false,
            ));
        }
        found
    }

    pub fn resolve(
        &self,
        query: &Query,
        kernel: Option<&Version>,
        sources: Sources,
    ) -> Option<Candidate> {
        let candidates = self.candidates(query, kernel, sources);
        let newest = candidates
            .iter()
            .map(|c| c.template.parsed_version())
            .max_by(version::newest)?;
        candidates
            .into_iter()
            .filter(|c| c.template.parsed_version() == newest)
            .min_by_key(|c| (!c.local, c.template.origin() != Some(BROMINE_MAINLINE)))
    }

    pub fn fetch(&mut self, candidate: Candidate) -> Result<Template> {
        if candidate.local {
            return Ok(candidate.template);
        }
        let listed = candidate.template;
        let url = listed
            .download_url()
            .with_context(|| format!("{listed} has no download location"))?;
        let archive = self
            .locations
            .downloads()
            .join(format!("{}.zip", listed.directory_name()?));
        self.out.info(&format!("Downloading {listed}"));
        self.remote.http().download(url, &archive)?;
        let fetched = self.install_archive(
            &archive,
            listed.origin().unwrap_or(LOCAL_ORIGIN),
            Some(&listed),
        );
        fs::remove_file(&archive).ok();
        fetched
    }

    pub fn fetch_path(&mut self, path: &Path) -> Result<Template> {
        if archive::is_zip(path) {
            return self.install_archive(path, LOCAL_ORIGIN, None);
        }
        let directory = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(Path::new("."))
        };
        let descriptor = Template::read_descriptor(&directory.join(DESCRIPTOR))?;
        let destination = self
            .locations
            .templates()
            .join(descriptor.directory_name()?);
        if !same_path(directory, &destination) {
            let destination = self.cache_directory(&descriptor)?;
            copy_directory(directory, &destination)?;
        }
        self.register(descriptor, &destination, LOCAL_ORIGIN)
    }

    fn install_archive(
        &mut self,
        archive: &Path,
        origin: &str,
        listed: Option<&Template>,
    ) -> Result<Template> {
        let mut descriptor = archive::read_descriptor(archive)?;
        if let Some(listed) = listed {
            descriptor.target = descriptor.target.or_else(|| listed.target.clone());
            descriptor.supported_kernels = descriptor
                .supported_kernels
                .or_else(|| listed.supported_kernels.clone());
        }
        let destination = self.cache_directory(&descriptor)?;
        archive::extract(archive, &destination)?;
        self.register(descriptor, &destination, origin)
    }

    fn cache_directory(&self, template: &Template) -> Result<PathBuf> {
        let destination = self.locations.templates().join(template.directory_name()?);
        if destination.exists() {
            fs::remove_dir_all(&destination)
                .with_context(|| format!("removing {}", destination.display()))?;
        }
        Ok(destination)
    }

    fn register(
        &mut self,
        mut template: Template,
        location: &Path,
        origin: &str,
    ) -> Result<Template> {
        template.location = Some(location.to_string_lossy().into_owned());
        template.set_origin(origin);
        self.state.register(template.clone());
        self.save()?;
        self.out.info(&format!("Fetched {template} from {origin}"));
        Ok(template)
    }

    pub fn purge(&mut self, template: &Template) -> Result<()> {
        let identifier = template.identifier();
        self.state
            .templates
            .retain(|t| t.identifier() != identifier);
        if let Some(location) = template.location.as_deref().map(Path::new)
            && location.starts_with(self.locations.templates())
            && location.is_dir()
        {
            fs::remove_dir_all(location)
                .with_context(|| format!("removing {}", location.display()))?;
        }
        self.save()
    }

    pub fn apply(
        &mut self,
        project: &mut Project,
        query: Query,
        request: ApplyRequest,
    ) -> Result<()> {
        let query = query.with_target(project.target());
        let kernel = project.kernel_version();
        let sources = Sources {
            offline: true,
            online: request.download,
            force_refresh: request.force_refresh,
        };
        let candidate = self
            .resolve(&query, kernel.as_ref(), sources)
            .with_context(|| format!("no template satisfies {query} for {}", project.target()))?;

        let mut add_liblvgl = false;
        if candidate.template.name == KERNEL {
            let from = kernel.as_ref().map(|v| v.major);
            let to = candidate.template.parsed_version().major;
            if from == Some(PROS_3) && to == PROS_4 {
                self.confirm_or_stop(
                    "Upgrading to PROS 4 makes breaking changes. Upgrade anyway?",
                )?;
                add_liblvgl = true;
            } else if from == Some(PROS_4) && to == PROS_3 {
                self.confirm_or_stop(
                    "Downgrading to PROS 3 makes breaking changes. Downgrade anyway?",
                )?;
            }
        }

        let template = self.fetch(candidate)?;
        let directory = project.directory().display().to_string();
        match project.action_for(&template) {
            Action::NotApplicable => {
                bail!("{template} does not apply to the project at {directory}")
            }
            action if request.force_apply || request.allows(action) => {
                project.apply(&template, request.options, &mut self.out.interaction())?;
                let text = format!("Finished applying {template} to {directory}");
                self.out.result(APPLY_KIND, &text, || text.clone());
                if add_liblvgl {
                    self.apply(project, Query::named(LIBLVGL), request.install_only())?;
                }
            }
            Action::AlreadyInstalled => {
                let text = format!("{template} is already installed in {directory}");
                self.out.result(APPLY_KIND, &text, || text.clone());
            }
            action => bail!("not applying {template}: it is {action}, and that was not allowed"),
        }
        Ok(())
    }

    fn confirm_or_stop(&self, question: &str) -> Result<()> {
        if !self.out.confirm(question, false) {
            bail!("stopped without changing the project");
        }
        Ok(())
    }

    pub fn new_project(&mut self, request: NewProject) -> Result<Project> {
        if !request.request.options.force_system
            && let Some(existing) = Project::find(&request.path)
        {
            bail!(
                "a project already exists at {}; delete it first",
                existing.display()
            );
        }
        let path = std::path::absolute(&request.path)?;
        if directories::BaseDirs::new().is_some_and(|dirs| dirs.home_dir() == path) {
            bail!("will not create a project in the home directory");
        }
        fs::create_dir_all(&path).with_context(|| format!("creating {}", path.display()))?;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let existed = Project::find(&path).is_some_and(|file| file.parent() == Some(&path));
        let mut project = Project::create(&path, &name, &request.target)?;

        let version = match request.version.trim() {
            "" | LATEST => ANY_VERSION,
            version => version,
        };
        let applied = version.parse::<Spec>().and_then(|spec| {
            let kernel = Query::named(KERNEL).with_version(spec);
            self.apply(&mut project, kernel, request.request)
        });
        if let Err(error) = applied {
            if !existed {
                fs::remove_file(project.file()).ok();
            }
            return Err(error);
        }

        if request.default_libraries {
            let major = project.kernel_version().map(|v| v.major);
            let target = project.target().to_owned();
            let libraries = DEFAULT_LIBRARIES
                .iter()
                .filter(|(kernel, libraries_target, _)| {
                    Some(*kernel) == major && *libraries_target == target
                })
                .flat_map(|(_, _, names)| names.iter());
            for library in libraries {
                if let Err(error) = self.apply(
                    &mut project,
                    Query::named(library),
                    request.request.install_only(),
                ) {
                    self.out
                        .warn(&format!("could not add {library}: {error:#}"));
                }
            }
        }
        Ok(project)
    }
}

fn same_path(a: &Path, b: &Path) -> bool {
    matches!((fs::canonicalize(a), fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b)
}

fn copy_directory(source: &Path, destination: &Path) -> Result<()> {
    fs::create_dir_all(destination)
        .with_context(|| format!("creating {}", destination.display()))?;
    for entry in fs::read_dir(source).with_context(|| format!("reading {}", source.display()))? {
        let entry = entry?;
        let target = destination.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_directory(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target)
                .with_context(|| format!("copying {}", entry.path().display()))?;
        }
    }
    Ok(())
}
