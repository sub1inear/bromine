/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use anyhow::{Result, bail};
use bromine_serial::Reporter;
use bromine_serial::device::Device;
use bromine_serial::ports::{self, PortKind};

use crate::output::{Output, Progress};

pub struct SerialReporter<'a> {
    out: &'a Output,
    progress: Option<(String, Progress<'a>)>,
}

impl<'a> SerialReporter<'a> {
    pub fn new(out: &'a Output) -> Self {
        Self {
            out,
            progress: None,
        }
    }

    fn finish_progress(&mut self) {
        self.progress = None;
    }
}

impl Reporter for SerialReporter<'_> {
    fn debug(&mut self, text: &str) {
        self.finish_progress();
        self.out.debug(text);
    }

    fn info(&mut self, text: &str) {
        self.finish_progress();
        self.out.info(text);
    }

    fn warn(&mut self, text: &str) {
        self.finish_progress();
        self.out.warn(text);
    }

    fn confirm(&mut self, question: &str, default: bool) -> bool {
        self.finish_progress();
        self.out.confirm(question, default)
    }

    fn progress(&mut self, task: &str, done: u64, total: u64) {
        if self.progress.as_ref().is_none_or(|(name, _)| name != task) {
            self.progress = Some((task.to_owned(), self.out.progress(task)));
        }
        if let Some((_, progress)) = &mut self.progress {
            progress.update(done, Some(total));
        }
    }
}

pub struct ResolvedPort {
    pub name: String,
    pub controller: bool,
}

pub fn resolve_v5_port(
    port: Option<&str>,
    kind: PortKind,
    quiet: bool,
    out: &Output,
) -> Result<Option<ResolvedPort>> {
    if let Some(port) = port {
        let controller = kind == PortKind::User
            && ports::find_v5_ports(kind)
                .unwrap_or_default()
                .iter()
                .any(|found| found.device == port && found.is_controller());
        return Ok(Some(ResolvedPort {
            name: port.to_owned(),
            controller,
        }));
    }
    let found = ports::find_v5_ports(kind)?;
    out.debug(&format!(
        "Ports: {}",
        found
            .iter()
            .map(|p| format!("{} ({})", p.device, p.description))
            .collect::<Vec<_>>()
            .join("; ")
    ));
    match found.as_slice() {
        [] => {
            if !quiet {
                out.error(
                    "No v5 ports were found! If you think you have a v5 plugged in, run this command again with the --debug flag",
                );
            }
            Ok(None)
        }
        [only] => {
            out.info(&format!("Automatically selected {}", only.device));
            Ok(Some(ResolvedPort {
                name: only.device.clone(),
                controller: kind == PortKind::User && only.is_controller(),
            }))
        }
        several => {
            if quiet {
                return Ok(None);
            }
            let choices: Vec<String> = several.iter().map(|p| p.device.clone()).collect();
            match out.choose(
                "Multiple v5 Brains were found. Please choose one to upload the program",
                &choices,
            ) {
                Some(index) => Ok(Some(ResolvedPort {
                    name: choices[index].clone(),
                    controller: kind == PortKind::User && several[index].is_controller(),
                })),
                None => bail!(
                    "multiple V5 ports were found ({}); pass the port to use",
                    choices.join(", ")
                ),
            }
        }
    }
}

pub fn open_system(port: Option<&str>, out: &Output) -> Result<Device> {
    let Some(port) = resolve_v5_port(port, PortKind::System, false, out)? else {
        bail!("no V5 system port was found");
    };
    Device::open(&port.name)
}
