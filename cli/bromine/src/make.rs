/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};

const MAKE: &str = "make";

pub fn run(directory: &Path, args: &[&str]) -> Result<()> {
    let status = Command::new(MAKE)
        .args(args)
        .current_dir(directory)
        .status()
        .with_context(|| {
            format!("could not run `{MAKE}`; is the toolchain installed and on PATH?")
        })?;
    if !status.success() {
        bail!("`{MAKE} {}` failed ({status})", args.join(" "));
    }
    Ok(())
}
