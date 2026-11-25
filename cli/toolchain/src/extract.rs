/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use lzma_rust2::XzReader;
use tar::Archive;
use zip::ZipArchive;

use crate::Format;

pub fn unpack(archive: &Path, format: Format, destination: &Path) -> Result<()> {
    let file = File::open(archive).with_context(|| format!("opening {}", archive.display()))?;
    let reader = BufReader::new(file);
    match format {
        Format::Zip => ZipArchive::new(reader)
            .and_then(|mut zip| zip.extract(destination))
            .with_context(|| format!("unpacking {}", archive.display())),
        Format::TarXz => {
            let mut tar = Archive::new(XzReader::new(reader, true));
            tar.set_preserve_permissions(true);
            tar.unpack(destination)
                .with_context(|| format!("unpacking {}", archive.display()))
        }
    }
}

pub fn single_directory(path: &Path) -> Result<Option<PathBuf>> {
    let mut entries = fs::read_dir(path)
        .with_context(|| format!("reading {}", path.display()))?
        .collect::<Result<Vec<_>, _>>()
        .with_context(|| format!("reading {}", path.display()))?;
    if entries.len() != 1 {
        return Ok(None);
    }
    let entry = entries.remove(0);
    Ok(entry.path().is_dir().then(|| entry.path()))
}
