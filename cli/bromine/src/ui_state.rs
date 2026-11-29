/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha1::{Digest, Sha1};

const EXTENSION: &str = "json";
const TEMPORARY_EXTENSION: &str = "json.tmp";

#[derive(Default, Serialize, Deserialize)]
struct Stored {
    project: PathBuf,
    apps: Map<String, Value>,
}

pub struct UiStateStore {
    file: PathBuf,
    project: PathBuf,
    lock: Mutex<()>,
}

fn project_key(project: &Path) -> String {
    let digest = Sha1::digest(project.to_string_lossy().as_bytes());
    digest.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

impl UiStateStore {
    pub fn new(directory: &Path, project: &Path) -> Self {
        let project = project.to_path_buf();
        let file = directory
            .join(project_key(&project))
            .with_extension(EXTENSION);
        Self {
            file,
            project,
            lock: Mutex::new(()),
        }
    }

    fn read(&self) -> Stored {
        fs::read(&self.file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn load(&self, app: &str) -> Value {
        let _guard = self.lock.lock();
        self.read()
            .apps
            .remove(app)
            .filter(Value::is_object)
            .unwrap_or_else(|| Value::Object(Map::new()))
    }

    pub fn save(&self, app: &str, key: &str, value: Value) -> Result<()> {
        let _guard = self.lock.lock();
        let mut stored = self.read();
        stored.project.clone_from(&self.project);
        let entry = stored
            .apps
            .entry(app)
            .or_insert_with(|| Value::Object(Map::new()));
        if !entry.is_object() {
            *entry = Value::Object(Map::new());
        }
        if let Value::Object(values) = entry {
            values.insert(key.to_owned(), value);
        }
        let directory = self.file.parent().context("state file has no directory")?;
        fs::create_dir_all(directory)
            .with_context(|| format!("cannot create {}", directory.display()))?;
        let temporary = self.file.with_extension(TEMPORARY_EXTENSION);
        fs::write(&temporary, serde_json::to_vec_pretty(&stored)?)
            .with_context(|| format!("cannot write {}", temporary.display()))?;
        fs::rename(&temporary, &self.file)
            .with_context(|| format!("cannot write {}", self.file.display()))
    }
}
