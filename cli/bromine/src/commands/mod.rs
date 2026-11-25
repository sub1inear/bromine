/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

mod conductor;
mod toolchain;

use anyhow::Result;

use crate::args::TemplateOptions;
use crate::cli::Command;
use crate::output::Output;

pub fn run(command: Command, options: TemplateOptions, out: &Output) -> Result<()> {
    match command {
        Command::Conductor(command) => conductor::run(*command, options, out),
        Command::Toolchain(command) => toolchain::run(command, out),
    }
}
