/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result};
use bromine_toolchain::Downloader;
use ureq::Agent;

const USER_AGENT: &str = concat!("bromine/", env!("CARGO_PKG_VERSION"));
const TIMEOUT: Duration = Duration::from_secs(30);
const DOWNLOAD_BUFFER: usize = 1 << 16;

pub struct Http {
    agent: Agent,
}

impl Http {
    pub fn new() -> Self {
        let config = Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .user_agent(USER_AGENT)
            .build();
        Self {
            agent: config.into(),
        }
    }

    pub fn text(&self, url: &str) -> Result<String> {
        self.agent
            .get(url)
            .call()
            .with_context(|| format!("requesting {url}"))?
            .body_mut()
            .read_to_string()
            .with_context(|| format!("reading {url}"))
    }

    pub fn download(&self, url: &str, destination: &Path) -> Result<()> {
        self.download_with_progress(url, destination, &mut |_, _| {})
    }

    pub fn download_with_progress(
        &self,
        url: &str,
        destination: &Path,
        progress: &mut dyn FnMut(u64, Option<u64>),
    ) -> Result<()> {
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
        }
        let mut response = self
            .agent
            .get(url)
            .config()
            .timeout_global(None)
            .timeout_connect(Some(TIMEOUT))
            .timeout_recv_response(Some(TIMEOUT))
            .timeout_per_read(Some(TIMEOUT))
            .build()
            .call()
            .with_context(|| format!("requesting {url}"))?;
        let total = response.body().content_length();
        let mut reader = response.body_mut().as_reader();
        let mut file = File::create(destination)
            .with_context(|| format!("creating {}", destination.display()))?;
        let mut buffer = vec![0; DOWNLOAD_BUFFER];
        let mut done = 0;
        progress(done, total);
        loop {
            let read = reader
                .read(&mut buffer)
                .with_context(|| format!("downloading {url}"))?;
            if read == 0 {
                break;
            }
            file.write_all(&buffer[..read])
                .with_context(|| format!("writing {}", destination.display()))?;
            done += read as u64;
            progress(done, total);
        }
        Ok(())
    }
}

impl Downloader for Http {
    fn download(
        &self,
        url: &str,
        destination: &Path,
        progress: &mut dyn FnMut(u64, Option<u64>),
    ) -> Result<()> {
        self.download_with_progress(url, destination, progress)
    }
}
