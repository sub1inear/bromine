/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use bromine_project::Template;
use serde::{Deserialize, Serialize};

pub const BROMINE_MAINLINE: &str = "bromine-mainline";
pub const BROMINE_MAINLINE_URL: &str =
    "https://sub1inear.github.io/bromine-os/depots/bromine-mainline.json";

#[derive(Debug, Serialize, Deserialize)]
pub struct State {
    #[serde(default)]
    pub depots: BTreeMap<String, String>,
    #[serde(default)]
    pub templates: Vec<Template>,
    #[serde(default)]
    pub imported_pros_cli: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            depots: BTreeMap::from([(
                BROMINE_MAINLINE.to_owned(),
                BROMINE_MAINLINE_URL.to_owned(),
            )]),
            templates: Vec::new(),
            imported_pros_cli: false,
        }
    }
}

impl State {
    pub fn load(path: &Path) -> Result<Option<Self>> {
        if !path.is_file() {
            return Ok(None);
        }
        let text =
            fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let mut state: Self =
            serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
        state.templates.retain(|t| {
            t.location
                .as_deref()
                .is_some_and(|location| Path::new(location).is_dir())
        });
        Ok(Some(state))
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
        }
        let mut text = serde_json::to_string_pretty(self)?;
        text.push('\n');
        fs::write(path, text).with_context(|| format!("writing {}", path.display()))
    }

    pub fn register(&mut self, template: Template) {
        let identifier = template.identifier();
        self.templates.retain(|t| t.identifier() != identifier);
        self.templates.push(template);
    }
}
