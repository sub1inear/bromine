/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

mod conductor;
mod doctor;
mod make;
mod path;
mod scope;
mod serial;
mod shim;
mod terminal;
mod toolchain;
mod ui;
mod upload;
mod v5;

use std::path::PathBuf;

use anyhow::Result;

use crate::args::TemplateOptions;
use crate::cli::{Command, MakeUploadArgs, PROJECT_DEFAULT};
use crate::output::Output;

pub fn run(command: Command, options: TemplateOptions, out: &Output) -> Result<()> {
    match command {
        Command::Make(args) => make::make(args, out),
        Command::BuildCompileCommands(args) => make::build_compile_commands(args, out),
        Command::MakeUpload(args) => make_upload(args, false, out),
        Command::MakeUploadTerminal(args) => make_upload(args, true, out),
        Command::Upload(args) => upload::upload(args, out),
        Command::UploadTerminal(args) => {
            upload::upload(args, out)?;
            terminal::after_upload(out)
        }
        Command::Lsusb(args) => upload::lsusb(args, out),
        Command::Terminal(args) => terminal::terminal(args, out),
        Command::V5(command) => v5::run(command, out),
        Command::Conductor(command) => conductor::run(*command, options, out),
        Command::Toolchain(command) => toolchain::run(command, out),
        Command::Shim(command) => shim::run(command, out),
        Command::Doctor(args) => doctor::doctor(args, out),
        Command::Path(command) => path::run(command, out),
        Command::Scope(command) => scope::run(command, out),
        Command::Ui(args) => ui::ui(args, out),
    }
}

fn make_upload(mut args: MakeUploadArgs, terminal: bool, out: &Output) -> Result<()> {
    let project = args
        .upload
        .project
        .get_or_insert_with(|| PathBuf::from(PROJECT_DEFAULT))
        .clone();
    make::make_project(&project, args.build_args, out)?;
    upload::upload(args.upload, out)?;
    if terminal {
        terminal::after_upload(out)?;
    }
    Ok(())
}
