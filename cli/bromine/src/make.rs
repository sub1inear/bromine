/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::collections::BTreeMap;
use std::env;
use std::ffi::{OsStr, OsString};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::thread;

use anyhow::{Context, Result, bail};
use serde::Serialize;

use crate::compile_commands::{self, Capture, Compilation, Destination, Language};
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
    let mut command = command()?;
    command.current_dir(directory).args(&build.args);
    if let Some(sandbox) = &sandbox {
        command.arg(format!(
            "{BINDIR_VARIABLE}={}",
            compile_commands::make_path(sandbox.path())
        ));
    }
    capture.configure(&mut command)?;
    let status = execute(command, build.echo, out)?;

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

fn execute(mut command: Command, echo: Echo, out: &Output) -> Result<ExitStatus> {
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
    thread::scope(|scope| {
        if let Some(stderr) = stderr {
            scope.spawn(|| forward(stderr, STDERR, out));
        }
        if let Some(stdout) = stdout {
            forward(stdout, STDOUT, out);
        }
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
