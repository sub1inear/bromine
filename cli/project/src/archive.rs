/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;

use anyhow::{Context, Result};
use serde_json::Value;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::paths;
use crate::template::{DESCRIPTOR, Template};

const ZIP_MAGIC: &[u8; 4] = b"PK\x03\x04";

pub fn is_zip(path: &Path) -> bool {
    let mut magic = [0u8; 4];
    path.is_file()
        && File::open(path)
            .and_then(|mut file| file.read_exact(&mut magic))
            .is_ok()
        && magic == *ZIP_MAGIC
}

pub fn read_descriptor(archive: &Path) -> Result<Template> {
    let mut zip = open(archive)?;
    let mut text = String::new();
    zip.by_name(DESCRIPTOR)
        .with_context(|| format!("{} has no {DESCRIPTOR}", archive.display()))?
        .read_to_string(&mut text)?;
    let value: Value =
        serde_json::from_str(&text).with_context(|| format!("parsing {DESCRIPTOR}"))?;
    Template::from_value(value)
}

pub fn extract(archive: &Path, destination: &Path) -> Result<()> {
    let mut zip = open(archive)?;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index)?;
        if entry.is_dir() {
            continue;
        }
        let raw_name = entry
            .name()
            .with_context(|| format!("unreadable entry name in {}", archive.display()))?;
        let name = paths::normalize(&raw_name)
            .with_context(|| format!("unsafe entry in {}", archive.display()))?;
        let target = paths::resolve(destination, &name);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
        }
        let mut file =
            File::create(&target).with_context(|| format!("creating {}", target.display()))?;
        io::copy(&mut entry, &mut file).with_context(|| format!("extracting {name}"))?;
    }
    Ok(())
}

pub fn write(
    archive: &Path,
    descriptor: &Template,
    root: &Path,
    files: &[(String, String)],
) -> Result<()> {
    let file = File::create(archive).with_context(|| format!("creating {}", archive.display()))?;
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    zip.start_file(DESCRIPTOR, options)?;
    zip.write_all(descriptor.descriptor()?.as_bytes())?;

    for (source, archived) in files {
        zip.start_file(archived.as_str(), options)?;
        let mut input = File::open(paths::resolve(root, source))
            .with_context(|| format!("reading {source}"))?;
        io::copy(&mut input, &mut zip)?;
    }
    zip.finish()?;
    Ok(())
}

fn open(archive: &Path) -> Result<ZipArchive<File>> {
    let file = File::open(archive).with_context(|| format!("opening {}", archive.display()))?;
    ZipArchive::new(file).with_context(|| format!("{} is not a zip archive", archive.display()))
}
