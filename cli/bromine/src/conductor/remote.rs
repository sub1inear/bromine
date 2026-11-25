/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result};
use bromine_project::{Template, depot};

use crate::http::Http;
use crate::output::Output;

const REFRESH_INTERVAL: Duration = Duration::from_secs(60);
const CACHE_EXTENSION: &str = "json";

pub struct Remote<'a> {
    http: Http,
    cache: PathBuf,
    out: &'a Output,
}

impl<'a> Remote<'a> {
    pub fn new(cache: &Path, out: &'a Output) -> Self {
        Self {
            http: Http::new(),
            cache: cache.to_path_buf(),
            out,
        }
    }

    pub fn http(&self) -> &Http {
        &self.http
    }

    pub fn templates(&self, name: &str, url: &str, force_refresh: bool) -> Result<Vec<Template>> {
        let cache = self.cache.join(file_name(name));
        let text = if !force_refresh && is_fresh(&cache) {
            read(&cache)?
        } else {
            match self.download(name, url) {
                Ok(text) => text,
                Err(error) if cache.is_file() => {
                    self.out.warn(&format!(
                        "could not update depot {name} ({error:#}), using the last copy"
                    ));
                    read(&cache)?
                }
                Err(error) => return Err(error),
            }
        };
        depot::parse(&text, name).with_context(|| format!("reading depot {name}"))
    }

    pub fn refresh(&self, name: &str, url: &str) -> Result<Vec<Template>> {
        let text = self.download(name, url)?;
        depot::parse(&text, name).with_context(|| format!("reading depot {name}"))
    }

    fn download(&self, name: &str, url: &str) -> Result<String> {
        self.out.debug(&format!("Updating depot {name} from {url}"));
        let text = self.http.text(url)?;
        fs::create_dir_all(&self.cache).ok();
        fs::write(self.cache.join(file_name(name)), &text).ok();
        Ok(text)
    }

    pub fn clear(&self) -> Result<()> {
        if self.cache.is_dir() {
            fs::remove_dir_all(&self.cache)
                .with_context(|| format!("removing {}", self.cache.display()))?;
        }
        Ok(())
    }
}

fn read(cache: &Path) -> Result<String> {
    fs::read_to_string(cache).with_context(|| format!("reading {}", cache.display()))
}

fn is_fresh(cache: &Path) -> bool {
    fs::metadata(cache)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
        .is_some_and(|age| age < REFRESH_INTERVAL)
}

fn file_name(depot: &str) -> String {
    let safe: String = depot
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("{safe}.{CACHE_EXTENSION}")
}
