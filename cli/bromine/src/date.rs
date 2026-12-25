/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::process::Command;

use anyhow::{Context, Result};

use crate::executables::PATH_VARIABLE;
use crate::scratch::Scratch;

const PREFIX: &str = "bromine-date-";
const NAME: &str = "date";
const OVERRIDE_VARIABLE: &str = "BB_OVERRIDE_APPLETS";
const SCRIPT: &str = r#"#!/bin/sh
if [ "$1" = "+%-z" ]; then
    busybox date +%z | busybox sed -E 's/^([+-])0+(.)/\1\2/'
else
    busybox date "$@"
fi
"#;

pub struct Date {
    scratch: Scratch,
}

impl Date {
    pub fn new() -> Result<Self> {
        let scratch = Scratch::new(PREFIX)?;
        let path = scratch.path().join(NAME);
        fs::write(&path, SCRIPT).with_context(|| format!("could not write {}", path.display()))?;
        Ok(Self { scratch })
    }

    pub fn configure(&self, command: &mut Command, search_path: &OsStr) -> Result<()> {
        let directories = [self.scratch.path().to_path_buf()]
            .into_iter()
            .chain(env::split_paths(search_path));
        let path: OsString = env::join_paths(directories)?;
        command
            .env(PATH_VARIABLE, path)
            .env(OVERRIDE_VARIABLE, NAME);
        Ok(())
    }
}
