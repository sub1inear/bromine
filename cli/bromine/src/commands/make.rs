/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::path::Path;

use anyhow::Result;
use bromine_project::Project;

use crate::cli::{BuildCompileCommandsArgs, MakeArgs};
use crate::compile_commands::Destination;
use crate::make::{self, Build, Echo};
use crate::output::Output;

const RESULT_KIND: &str = "make";
const STDOUT_PATH: &str = "-";

pub fn make(args: MakeArgs, out: &Output) -> Result<()> {
    make_project(&args.project.project, args.build_args, out)
}

pub fn make_project(project: &Path, build_args: Vec<String>, out: &Output) -> Result<()> {
    run(project, Build::new(build_args), out)
}

pub fn build_compile_commands(args: BuildCompileCommandsArgs, out: &Output) -> Result<()> {
    let database = args
        .compile_commands
        .map(|path| match path == Path::new(STDOUT_PATH) {
            true => Destination::Stdout,
            false => Destination::File(path),
        });
    let build = Build {
        args: args.build_args,
        echo: match args.suppress_output {
            true => Echo::Suppress,
            false => Echo::Show,
        },
        database,
        sandbox: args.sandbox,
    };
    run(&args.project.project, build, out)
}

fn run(project: &Path, build: Build, out: &Output) -> Result<()> {
    let project = Project::open(project)?;
    let quiet = matches!(build.database, Some(Destination::Stdout));
    let outcome = make::build(project.directory(), build, out)?;
    if !quiet {
        out.result(RESULT_KIND, &outcome, String::new);
    }
    Ok(())
}
