/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::path::PathBuf;

use anyhow::Result;
use bromine_toolchain::{Archive, Format, Stage, install_archive};

use crate::http::Http;
use crate::locations::Locations;
use crate::output::Output;

const UI_VERSION: &str = "0.1.0";
const UI_SHA256: &str = "0acc0e551602d7bd3ee3d632e1c7ec433919110cf53c7b22f1dbd65ca4a6386e";
const RELEASES: &str = "https://github.com/sub1inear/bromine/releases/download";
const ENTRY: &str = "path/index.html";

pub fn is_pinned() -> bool {
    !UI_SHA256.is_empty()
}

pub fn ensure(locations: &Locations, out: &Output) -> Result<PathBuf> {
    let destination = locations.ui(UI_VERSION);
    if destination.join(ENTRY).is_file() {
        return Ok(destination);
    }
    let url = format!("{RELEASES}/ui-v{UI_VERSION}/bromine-ui-{UI_VERSION}.zip");
    let archive = Archive {
        url: &url,
        sha256: UI_SHA256,
        format: Format::Zip,
    };
    let label = format!("Bromine UI {UI_VERSION}");
    let mut download = out.progress(&format!("Downloading {label}"));
    install_archive(
        &archive,
        &locations.downloads(),
        &destination,
        &Http::new(),
        &mut |stage| match stage {
            Stage::Downloading { done, total } => download.update(done, total),
            Stage::Verifying => out.debug(&format!("Verifying {}", archive.file_name())),
            Stage::Extracting => out.debug(&format!("Unpacking {}", archive.file_name())),
        },
    )?;
    drop(download);
    if !destination.join(ENTRY).is_file() {
        anyhow::bail!("{label} unpacked without {ENTRY}");
    }
    out.info(&format!("Installed {label} in {}", destination.display()));
    Ok(destination)
}
