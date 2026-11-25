/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

mod args;
mod cli;
mod commands;
mod compile_commands;
mod conductor;
mod http;
mod locations;
mod make;
mod output;
mod scratch;

use std::process::ExitCode;

use clap::{CommandFactory, FromArgMatches};

use cli::{Cli, ConductorCommand, GlobalArgs, LogLevel};
use output::{Level, Mode, Output};

fn main() -> ExitCode {
    let mut raw = std::env::args_os().skip(1);
    if raw
        .next()
        .is_some_and(|first| first == compile_commands::WRAPPER_COMMAND)
    {
        return compile_commands::wrap(raw.collect());
    }
    let root = Cli::command();
    let (args, options) = args::split(
        &root,
        std::env::args().collect(),
        &ConductorCommand::ACCEPTS_TEMPLATE_OPTIONS,
    );
    let cli = match root
        .try_get_matches_from(args)
        .and_then(|matches| Cli::from_arg_matches(&matches))
    {
        Ok(cli) => cli,
        Err(error) => error.exit(),
    };
    let out = Output::new(mode(&cli.global), threshold(&cli.global));
    match commands::run(cli.command, options, &out) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            out.error(&format!("{error:#}"));
            ExitCode::FAILURE
        }
    }
}

fn mode(global: &GlobalArgs) -> Mode {
    match (global.json, global.machine_output) {
        (true, _) => Mode::Json,
        (false, true) => Mode::Machine,
        (false, false) => Mode::Human,
    }
}

fn threshold(global: &GlobalArgs) -> Level {
    if global.debug || global.verbose {
        return Level::Debug;
    }
    match global.log {
        Some(LogLevel::Debug) => Level::Debug,
        Some(LogLevel::Warning) => Level::Warning,
        Some(LogLevel::Error | LogLevel::Critical) => Level::Error,
        Some(LogLevel::Info) | None => Level::Info,
    }
}
