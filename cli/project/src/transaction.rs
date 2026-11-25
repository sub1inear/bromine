/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::paths::{self, SEPARATOR};

#[derive(Debug)]
pub struct Transaction {
    root: PathBuf,
    additions: BTreeMap<String, PathBuf>,
    removals: BTreeSet<String>,
}

#[derive(Debug, Default)]
pub struct Summary {
    pub added: Vec<String>,
    pub removed: Vec<String>,
}

impl Transaction {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            additions: BTreeMap::new(),
            removals: BTreeSet::new(),
        }
    }

    pub fn add(&mut self, path: &str, source_root: &Path) -> Result<()> {
        let path = paths::normalize(path)?;
        self.removals.remove(&path);
        self.additions.insert(path, source_root.to_path_buf());
        Ok(())
    }

    pub fn remove(&mut self, path: &str) -> Result<()> {
        let path = paths::normalize(path)?;
        self.additions.remove(&path);
        self.removals.insert(path);
        Ok(())
    }

    pub fn exists(&self, path: &str) -> bool {
        let Ok(path) = paths::normalize(path) else {
            return false;
        };
        self.additions.contains_key(&path)
            || (!self.removals.contains(&path) && paths::resolve(&self.root, &path).is_file())
    }

    pub fn commit(self, remove_empty_directories: bool) -> Result<Summary> {
        let mut summary = Summary::default();
        let mut removals: Vec<_> = self.removals.into_iter().collect();
        removals.sort_by_key(|path| std::cmp::Reverse(path.matches(SEPARATOR).count()));
        for file in removals {
            let target = paths::resolve(&self.root, &file);
            if target.is_file() {
                fs::remove_file(&target)
                    .with_context(|| format!("removing {}", target.display()))?;
                summary.removed.push(file);
            }
            if remove_empty_directories {
                remove_empty_parents(&self.root, &target)?;
            }
        }
        for (file, source_root) in self.additions {
            let source = paths::resolve(&source_root, &file);
            if !source.is_file() {
                continue;
            }
            let target = paths::resolve(&self.root, &file);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)
                    .with_context(|| format!("creating {}", parent.display()))?;
            }
            fs::copy(&source, &target).with_context(|| format!("copying {}", source.display()))?;
            summary.added.push(file);
        }
        Ok(summary)
    }
}

fn remove_empty_parents(root: &Path, file: &Path) -> Result<()> {
    let mut directory = file.parent();
    while let Some(dir) = directory.filter(|dir| *dir != root && dir.starts_with(root)) {
        let is_empty = fs::read_dir(dir)
            .map(|mut entries| entries.next().is_none())
            .unwrap_or(false);
        if !is_empty {
            break;
        }
        fs::remove_dir(dir).with_context(|| format!("removing {}", dir.display()))?;
        directory = dir.parent();
    }
    Ok(())
}
