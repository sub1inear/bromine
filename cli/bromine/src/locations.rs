/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::env;
use std::path::PathBuf;

use anyhow::{Context, Result};
use bromine_toolchain::Toolchains;
use directories::{BaseDirs, ProjectDirs};

const HOME_VARIABLE: &str = "BROMINE_HOME";
const APPLICATION: &str = "bromine";
const STATE_FILE: &str = "conductor.json";
const TEMPLATES: &str = "templates";
const DEPOTS: &str = "depots";
const DOWNLOADS: &str = "downloads";
const TOOLCHAINS: &str = "toolchains";
const UI: &str = "ui";
const UI_STATE: &str = "ui-state";
const PROS_CLI_APPLICATION: &str = "PROS";
const PROS_CLI_POSIX_APPLICATION: &str = "pros";
const PROS_CLI_CONDUCTOR: &str = "conductor.pros";

#[derive(Debug, Clone)]
pub struct Locations {
    config: PathBuf,
    cache: PathBuf,
    data: PathBuf,
    local_data: PathBuf,
}

impl Locations {
    pub fn new() -> Result<Self> {
        if let Some(home) = env::var_os(HOME_VARIABLE).filter(|v| !v.is_empty()) {
            let home = PathBuf::from(home);
            return Ok(Self {
                config: home.clone(),
                cache: home.join("cache"),
                data: home.clone(),
                local_data: home,
            });
        }
        let dirs = ProjectDirs::from("", "", APPLICATION)
            .context("no home directory to store settings in")?;
        Ok(Self {
            config: dirs.config_dir().to_path_buf(),
            cache: dirs.cache_dir().to_path_buf(),
            data: dirs.data_dir().to_path_buf(),
            local_data: dirs.data_local_dir().to_path_buf(),
        })
    }

    pub fn state_file(&self) -> PathBuf {
        self.config.join(STATE_FILE)
    }

    pub fn templates(&self) -> PathBuf {
        self.data.join(TEMPLATES)
    }

    pub fn depot_cache(&self) -> PathBuf {
        self.cache.join(DEPOTS)
    }

    pub fn downloads(&self) -> PathBuf {
        self.cache.join(DOWNLOADS)
    }

    pub fn toolchains(&self) -> Toolchains {
        Toolchains::new(self.local_data.join(TOOLCHAINS), self.downloads())
    }

    pub fn ui_state(&self) -> PathBuf {
        self.data.join(UI_STATE)
    }

    pub fn ui(&self, version: &str) -> PathBuf {
        self.local_data.join(UI).join(version)
    }

    pub fn pros_cli_conductor() -> Option<PathBuf> {
        let base = BaseDirs::new()?;
        let directory = if cfg!(any(windows, target_os = "macos")) {
            base.config_dir().join(PROS_CLI_APPLICATION)
        } else {
            base.config_dir().join(PROS_CLI_POSIX_APPLICATION)
        };
        Some(directory.join(PROS_CLI_CONDUCTOR)).filter(|path| path.is_file())
    }
}
