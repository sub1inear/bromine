/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde::Serialize;

use crate::compile_commands::{self, Capture, Compilation, Destination, Language, WRAPPER_COMMAND};
use crate::executables::{self, PATH_VARIABLE};
use crate::locations::Locations;
use crate::output::Output;
use crate::scratch::Scratch;

pub const MAKE: &str = "make";
pub const COMPILER: &str = "arm-none-eabi-gcc";
const SHELL_VARIABLE: &str = "SHELL";
const SYSTEM_TOOLCHAIN_VARIABLE: &str = "BROMINE_SYSTEM_TOOLCHAIN";
const DISABLED: &str = "0";
const BINDIR_VARIABLE: &str = "BINDIR";
const SANDBOX_PREFIX: &str = "bromine-sandbox-";
const STDOUT: &str = "stdout";
const STDERR: &str = "stderr";
const DRY_RUN_FLAG: &str = "--dry-run";
const OUTPUT_FLAG: &str = " -o ";
const QUOTE_CHARACTERS: [char; 3] = ['"', '\'', ','];
const COMPILE_TASK: &str = "Compiling";
const FINAL_STEPS: u64 = 1;
const POLL_INTERVAL: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Echo {
    Show,
    Suppress,
}

pub struct Build {
    pub args: Vec<String>,
    pub echo: Echo,
    pub database: Option<Destination>,
    pub sandbox: bool,
}

impl Build {
    pub fn new(args: Vec<String>) -> Self {
        Self {
            args,
            echo: Echo::Show,
            database: None,
            sandbox: false,
        }
    }
}

#[derive(Serialize)]
pub struct Outcome {
    pub compile_commands: Option<String>,
    pub entries: usize,
}

pub fn run(directory: &Path, args: &[&str], out: &Output) -> Result<()> {
    build(
        directory,
        Build::new(args.iter().map(|arg| (*arg).to_owned()).collect()),
        out,
    )?;
    Ok(())
}

pub fn build(directory: &Path, build: Build, out: &Output) -> Result<Outcome> {
    let capture = Capture::new()?;
    let sandbox = build
        .sandbox
        .then(|| Scratch::new(SANDBOX_PREFIX))
        .transpose()?;
    let prepare = |flags: &[&str]| -> Result<Command> {
        let mut command = command()?;
        command.current_dir(directory).args(flags).args(&build.args);
        if let Some(sandbox) = &sandbox {
            command.arg(format!(
                "{BINDIR_VARIABLE}={}",
                compile_commands::make_path(sandbox.path())
            ));
        }
        capture.configure(&mut command)?;
        Ok(command)
    };
    let planned = match out.json() && build.echo == Echo::Show {
        true => planned(prepare(&[DRY_RUN_FLAG])?),
        false => 0,
    };
    let watch = (planned > 0).then(|| Watch {
        directory: capture.directory(),
        total: planned + FINAL_STEPS,
    });
    let status = execute(prepare(&[])?, build.echo, out, watch)?;

    let compilations = capture.compilations()?;
    let destination = build
        .database
        .unwrap_or_else(|| Destination::Project(directory.join(compile_commands::FILE_NAME)));
    let written = match compilations.is_empty() {
        true => None,
        false => {
            let mut sysroots = BTreeMap::new();
            for language in Compilation::languages(&compilations) {
                sysroots.insert(language, sysroot(directory, language)?);
            }
            compile_commands::write(&destination, &compilations, &sysroots)?;
            match &destination {
                Destination::Project(path) | Destination::File(path) => {
                    Some(path.display().to_string())
                }
                Destination::Stdout => None,
            }
        }
    };
    if let Some(path) = &written {
        out.debug(&format!(
            "Wrote {} compile commands to {path}",
            compilations.len()
        ));
    }
    if !status.success() {
        bail!("failed to build the project (`{MAKE}` {status})");
    }
    Ok(Outcome {
        compile_commands: written,
        entries: compilations.len(),
    })
}

fn sysroot(directory: &Path, language: Language) -> Result<Vec<String>> {
    let target = language.sysroot_target();
    let output = command()?
        .arg(target)
        .current_dir(directory)
        .stdin(Stdio::null())
        .output()
        .with_context(|| format!("could not run `{MAKE} {target}`"))?;
    let text = String::from_utf8_lossy(&output.stderr) + String::from_utf8_lossy(&output.stdout);
    Ok(compile_commands::search_list(&text))
}

fn planned(mut command: Command) -> u64 {
    let Ok(output) = command.stdin(Stdio::null()).stderr(Stdio::null()).output() else {
        return 0;
    };
    if !output.status.success() {
        return 0;
    }
    let marker = format!(" {WRAPPER_COMMAND} ");
    let text = String::from_utf8_lossy(&output.stdout);
    let outputs: BTreeSet<&str> = text
        .lines()
        .filter_map(|line| line.split_once(&marker))
        .map(|(_, rest)| {
            rest.split_once(OUTPUT_FLAG)
                .and_then(|(_, path)| path.split_whitespace().next())
                .unwrap_or(rest)
                .trim_matches(QUOTE_CHARACTERS)
        })
        .collect();
    outputs.len() as u64
}

struct Watch<'a> {
    directory: &'a Path,
    total: u64,
}

impl Watch<'_> {
    fn run(&self, finished: &AtomicBool, out: &Output) {
        let mut progress = out.progress(COMPILE_TASK);
        while !finished.load(Ordering::Relaxed) {
            let started = fs::read_dir(self.directory).map_or(0, |entries| entries.count()) as u64;
            progress.update(started.min(self.total - FINAL_STEPS), Some(self.total));
            thread::sleep(POLL_INTERVAL);
        }
    }
}

fn execute(
    mut command: Command,
    echo: Echo,
    out: &Output,
    watch: Option<Watch>,
) -> Result<ExitStatus> {
    let program = command.get_program().to_string_lossy().into_owned();
    let spawn_error = || format!("could not run `{program}`");
    if echo == Echo::Suppress {
        return command
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .with_context(spawn_error);
    }
    if !out.captures_output() {
        return command.status().with_context(spawn_error);
    }
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(spawn_error)?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let finished = AtomicBool::new(false);
    thread::scope(|scope| {
        if let Some(watch) = &watch {
            scope.spawn(|| watch.run(&finished, out));
        }
        let errors = stderr.map(|stderr| scope.spawn(|| forward(stderr, STDERR, out)));
        if let Some(stdout) = stdout {
            forward(stdout, STDOUT, out);
        }
        if let Some(errors) = errors {
            errors.join().ok();
        }
        finished.store(true, Ordering::Relaxed);
    });
    Ok(child.wait()?)
}

fn forward(stream: impl Read, name: &str, out: &Output) {
    let mut reader = BufReader::new(stream);
    let mut line = Vec::new();
    while reader
        .read_until(b'\n', &mut line)
        .is_ok_and(|read| read > 0)
    {
        let text = String::from_utf8_lossy(&line);
        out.stream(name, text.trim_end_matches(['\r', '\n']));
        line.clear();
    }
}

pub struct Toolchain {
    pub system: bool,
    pub make: PathBuf,
    pub search_path: Option<OsString>,
}

impl Toolchain {
    pub fn resolve() -> Result<Self> {
        if system_toolchain() {
            return Ok(Self {
                system: true,
                make: PathBuf::from(MAKE),
                search_path: None,
            });
        }
        let toolchains = Locations::new()?.toolchains();
        if !toolchains.is_complete() {
            bail!(
                "the toolchain is not installed; run `bromine toolchain install`, or set                  {SYSTEM_TOOLCHAIN_VARIABLE}=1 to use `{MAKE}` and `{COMPILER}` from PATH"
            );
        }
        Ok(Self {
            system: false,
            make: toolchains.make().unwrap_or_else(|| PathBuf::from(MAKE)),
            search_path: Some(toolchains.search_path(env::var_os(PATH_VARIABLE))?),
        })
    }

    pub fn find(&self, name: &str) -> Option<PathBuf> {
        match &self.search_path {
            Some(path) => executables::find_in(name, Some(path)),
            None => executables::find(name),
        }
    }

    pub fn command(&self, program: &Path) -> Command {
        let mut command = Command::new(program);
        if let Some(path) = &self.search_path {
            command.env(PATH_VARIABLE, path);
        }
        if cfg!(windows) && !self.system {
            command.env_remove(SHELL_VARIABLE);
        }
        command
    }
}

fn command() -> Result<Command> {
    let toolchain = Toolchain::resolve()?;
    Ok(toolchain.command(&toolchain.make))
}

fn system_toolchain() -> bool {
    env::var_os(SYSTEM_TOOLCHAIN_VARIABLE)
        .is_some_and(|value| !value.is_empty() && value != OsStr::new(DISABLED))
}
