/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::cell::Cell;
use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use bromine_toolchain::{Archive, COMPONENTS, Downloader, Format, install_archive};
use sha2::{Digest, Sha256};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

const URL: &str = "https://example.com/files/tools.zip";
const TOOL: &str = "bin/tool";

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let name = format!("bromine-toolchain-{}-{name}", std::process::id());
        Self(std::env::temp_dir().join(name))
    }

    fn install(&self, sha256: &str, source: &Source) -> Result<()> {
        let archive = Archive {
            url: URL,
            sha256,
            format: Format::Zip,
        };
        install_archive(
            &archive,
            &self.0.join("downloads"),
            &self.0.join("toolchains/tools"),
            source,
            &mut |_| {},
        )
    }

    fn tool(&self) -> Option<String> {
        fs::read_to_string(self.0.join("toolchains/tools").join(TOOL)).ok()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

struct Source {
    data: Option<Vec<u8>>,
    requests: Cell<usize>,
}

impl Source {
    fn new(data: Option<&[u8]>) -> Self {
        Self {
            data: data.map(<[u8]>::to_vec),
            requests: Cell::new(0),
        }
    }
}

impl Downloader for Source {
    fn download(
        &self,
        url: &str,
        destination: &Path,
        _progress: &mut dyn FnMut(u64, Option<u64>),
    ) -> Result<()> {
        assert_eq!(url, URL);
        self.requests.set(self.requests.get() + 1);
        match &self.data {
            Some(data) => Ok(fs::write(destination, data)?),
            None => bail!("offline"),
        }
    }
}

fn package(files: &[(&str, &str)]) -> (Vec<u8>, String) {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, text) in files {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    let data = zip.finish().unwrap().into_inner();
    let digest = Sha256::digest(&data);
    let hash = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    (data, hash)
}

#[test]
fn a_verified_archive_is_unpacked_and_reused() {
    let scratch = Scratch::new("verified");
    let (data, hash) = package(&[("tools-1.0/bin/tool", "one"), ("tools-1.0/readme", "")]);
    let source = Source::new(Some(&data));
    scratch.install(&hash, &source).unwrap();
    assert_eq!(scratch.tool().as_deref(), Some("one"));
    scratch.install(&hash.to_uppercase(), &source).unwrap();
    assert_eq!(source.requests.get(), 1);
    assert_eq!(scratch.tool().as_deref(), Some("one"));
}

#[test]
fn archives_without_a_top_directory_unpack_too() {
    let scratch = Scratch::new("flat");
    let (data, hash) = package(&[(TOOL, "flat"), ("readme", "")]);
    scratch.install(&hash, &Source::new(Some(&data))).unwrap();
    assert_eq!(scratch.tool().as_deref(), Some("flat"));
}

#[test]
fn a_bad_download_keeps_the_working_install() {
    let scratch = Scratch::new("tampered");
    let (old, old_hash) = package(&[("tools-1.0/bin/tool", "old")]);
    let (new, new_hash) = package(&[("tools-2.0/bin/tool", "new")]);
    scratch
        .install(&old_hash, &Source::new(Some(&old)))
        .unwrap();
    for data in [Some(&old[..]), Some(&new[..new.len() - 1]), Some(b""), None] {
        assert!(scratch.install(&new_hash, &Source::new(data)).is_err());
        assert_eq!(scratch.tool().as_deref(), Some("old"));
    }
    scratch
        .install(&new_hash, &Source::new(Some(&new)))
        .unwrap();
    assert_eq!(scratch.tool().as_deref(), Some("new"));
}

#[test]
fn an_archive_cannot_write_outside_its_directory() {
    let scratch = Scratch::new("escape");
    let (data, hash) = package(&[("../../escaped", "evil"), (TOOL, "tool")]);
    scratch.install(&hash, &Source::new(Some(&data))).ok();
    assert!(!scratch.0.join("escaped").exists());
    assert!(!scratch.0.join("toolchains/escaped").exists());
}

#[test]
fn every_component_is_pinned_to_a_hash() {
    assert!(!COMPONENTS.is_empty());
    for component in COMPONENTS {
        assert!(component.url.starts_with("https://"), "{}", component.name);
        assert_eq!(component.sha256.len(), 64, "{}", component.name);
        assert!(
            component.sha256.chars().all(|c| c.is_ascii_hexdigit()),
            "{}",
            component.name
        );
        assert!(!component.tools.is_empty(), "{}", component.name);
    }
}
