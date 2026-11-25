/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

mod extract;
mod pinned;

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};

pub use pinned::{COMPONENTS, Component, Format};

const STAGING_PREFIX: &str = ".staging-";
const PARTIAL_SUFFIX: &str = ".part";
const HASH_BUFFER: usize = 1 << 16;
const RENAME_ATTEMPTS: u32 = 5;
const RENAME_DELAY: Duration = Duration::from_millis(400);

pub trait Downloader {
    fn download(
        &self,
        url: &str,
        destination: &Path,
        progress: &mut dyn FnMut(u64, Option<u64>),
    ) -> Result<()>;
}

#[derive(Debug, Clone, Copy)]
pub enum Stage {
    Downloading { done: u64, total: Option<u64> },
    Verifying,
    Extracting,
}

#[derive(Debug, Clone)]
pub struct Toolchains {
    root: PathBuf,
    downloads: PathBuf,
}

impl Toolchains {
    pub fn new(root: PathBuf, downloads: PathBuf) -> Self {
        Self { root, downloads }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn location(&self, component: &Component) -> PathBuf {
        self.root.join(component.directory)
    }

    pub fn is_installed(&self, component: &Component) -> bool {
        component
            .tools
            .iter()
            .all(|tool| self.tool_path(component, tool).is_file())
    }

    pub fn is_complete(&self) -> bool {
        !COMPONENTS.is_empty() && COMPONENTS.iter().all(|c| self.is_installed(c))
    }

    pub fn bin_directories(&self) -> Vec<PathBuf> {
        COMPONENTS
            .iter()
            .map(|c| self.location(c).join(c.bin))
            .collect()
    }

    pub fn make(&self) -> Option<PathBuf> {
        COMPONENTS.iter().find_map(|component| {
            component
                .tools
                .iter()
                .find(|tool| **tool == pinned::MAKE)
                .map(|tool| self.tool_path(component, tool))
        })
    }

    pub fn search_path(&self, existing: Option<OsString>) -> Result<OsString> {
        let mut directories = self.bin_directories();
        if let Some(existing) = existing {
            directories.extend(std::env::split_paths(&existing));
        }
        std::env::join_paths(directories).context("a toolchain directory contains a separator")
    }

    pub fn unused(&self) -> Result<Vec<String>> {
        let entries = match fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => {
                return Err(error).with_context(|| format!("reading {}", self.root.display()));
            }
        };
        let mut unused = Vec::new();
        for entry in entries {
            let entry = entry.with_context(|| format!("reading {}", self.root.display()))?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.path().is_dir() && !COMPONENTS.iter().any(|c| c.directory == name) {
                unused.push(name);
            }
        }
        unused.sort();
        Ok(unused)
    }

    pub fn install(
        &self,
        component: &Component,
        downloader: &dyn Downloader,
        progress: &mut dyn FnMut(Stage),
    ) -> Result<()> {
        let archive = self.downloads.join(component.file_name());
        if !matches_hash(&archive, component.sha256)? {
            let partial = with_suffix(&archive, PARTIAL_SUFFIX);
            downloader.download(component.url, &partial, &mut |done, total| {
                progress(Stage::Downloading { done, total })
            })?;
            progress(Stage::Verifying);
            if !matches_hash(&partial, component.sha256)? {
                fs::remove_file(&partial).ok();
                bail!(
                    "{} does not match its pinned SHA-256; the download may be corrupt or tampered with",
                    component.url
                );
            }
            fs::rename(&partial, &archive)
                .with_context(|| format!("renaming {}", partial.display()))?;
        }
        progress(Stage::Extracting);
        let staging = self
            .root
            .join(format!("{STAGING_PREFIX}{}", component.directory));
        remove_directory(&staging)?;
        fs::create_dir_all(&staging).with_context(|| format!("creating {}", staging.display()))?;
        extract::unpack(&archive, component.format, &staging)?;
        let content = extract::single_directory(&staging)?.unwrap_or_else(|| staging.clone());
        let destination = self.location(component);
        remove_directory(&destination)?;
        rename_with_retry(&content, &destination)?;
        remove_directory(&staging)?;
        if !self.is_installed(component) {
            bail!(
                "{} {} unpacked without its expected tools",
                component.name,
                component.version
            );
        }
        Ok(())
    }

    pub fn remove(&self, name: &str) -> Result<()> {
        remove_directory(&self.root.join(name))
    }

    fn tool_path(&self, component: &Component, tool: &str) -> PathBuf {
        let mut path = self.location(component).join(component.bin).join(tool);
        if cfg!(windows) {
            path.set_extension(std::env::consts::EXE_EXTENSION);
        }
        path
    }
}

fn matches_hash(path: &Path, expected: &str) -> Result<bool> {
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error).with_context(|| format!("opening {}", path.display())),
    };
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; HASH_BUFFER];
    loop {
        let read = file
            .read(&mut buffer)
            .with_context(|| format!("reading {}", path.display()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let digest = hasher.finalize();
    let actual: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(actual.eq_ignore_ascii_case(expected))
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

fn remove_directory(path: &Path) -> Result<()> {
    match fs::remove_dir_all(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error).with_context(|| format!("removing {}", path.display())),
    }
}

fn rename_with_retry(from: &Path, to: &Path) -> Result<()> {
    let mut attempt = 1;
    loop {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(_) if attempt < RENAME_ATTEMPTS => {
                attempt += 1;
                thread::sleep(RENAME_DELAY);
            }
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("moving {} to {}", from.display(), to.display()));
            }
        }
    }
}
