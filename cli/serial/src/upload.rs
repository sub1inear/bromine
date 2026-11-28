/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write as _;

use anyhow::Result;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD_NO_PAD;
use chrono::{Local, NaiveDate, NaiveDateTime, Timelike};
use flate2::{Compression, GzBuilder};
use md5::{Digest, Md5};
use vex_v5_serial::protocol::cdc2::file::FileTransferTarget;
use vex_v5_serial::protocol::{VEX_CRC32, Version};

use crate::Reporter;
use crate::device::{AfterUpload, Device, QSPI_ADDRESS, Vendor, WriteRequest, vendor_from_id};

const NAME_LIMIT: usize = 23;
const OLD_LINK_LIMIT: usize = 17;
const OLD_LINK_FIRMWARE: Version = Version {
    major: 1,
    minor: 0,
    build: 0,
    beta: 27,
};
const MAX_LIBRARIES: usize = 3;
const TAIL_CHECK_BYTES: u32 = 512;
const GZIP_UNKNOWN_OS: u8 = 255;
const J2000: NaiveDate = NaiveDate::from_ymd_opt(2000, 1, 1).unwrap();
pub const HOT_ADDRESS: u32 = 0x0780_0000;
pub const DEFAULT_ICON: &str = "USER902x.bmp";
pub const DEFAULT_DESCRIPTION: &str = "Made with PROS";
pub const IDE: &str = "PROS";
const DEFAULT_PROGRAM_VERSION: &str = "0.0.0";
const BIN: &str = "bin";
const QUIRK_MASK: i64 = 0xff;
const STAMP_FORMAT: &str = "%Y-%m-%d-%H%M%S";
const INI: &str = "ini";
const LIBRARY_LABEL: &str = "Uploading library";
const BIN_LABEL: &str = "Uploading program";
const INI_LABEL: &str = "Uploading program details";

pub const ICONS: [(&str, &str); 10] = [
    ("pros", "USER902x.bmp"),
    ("pizza", "USER003x.bmp"),
    ("planet", "USER013x.bmp"),
    ("alien", "USER027x.bmp"),
    ("ufo", "USER029x.bmp"),
    ("robot", "USER011x.bmp"),
    ("clawbot", "USER010x.bmp"),
    ("question", "USER002x.bmp"),
    ("X", "USER001x.bmp"),
    ("power", "USER012x.bmp"),
];

pub struct Library {
    pub data: Vec<u8>,
    pub templates: Vec<String>,
    pub address: u32,
}

pub struct Program {
    pub name: String,
    pub file_name: Option<String>,
    pub slot: u8,
    pub data: Vec<u8>,
    pub address: u32,
    pub library: Option<Library>,
    pub icon: String,
    pub description: String,
    pub ide_version: String,
    pub program_version: Option<String>,
    pub ini_overrides: BTreeMap<String, Vec<(String, String)>>,
    pub after: AfterUpload,
    pub compress: bool,
    pub order: WriteOrder,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteOrder {
    StopThenIni,
    BinThenIni,
}

impl WriteOrder {
    pub fn from_quirk(quirk: i64) -> Option<Self> {
        match quirk & QUIRK_MASK {
            0 => Some(Self::StopThenIni),
            1 => Some(Self::BinThenIni),
            _ => None,
        }
    }
}

pub fn upload(device: &mut Device, program: Program, report: &mut dyn Reporter) -> Result<()> {
    device.enter_download_channel(|text| report.info(text))?;
    let outcome = write_program(device, program, report);
    if device.leave_download_channel()? {
        report.info("V5 has been transferred back to pit channel");
    }
    outcome
}

fn write_program(device: &mut Device, program: Program, report: &mut dyn Reporter) -> Result<()> {
    let name = truncate(&program.name, NAME_LIMIT);
    let display = match &program.file_name {
        Some(file) => format!("\"{name}\" ({file})"),
        None => format!("\"{name}\""),
    };
    let mut action = format!(
        "Uploading program {display} to V5 slot {} on {}",
        program.slot,
        device.port()
    );
    if program.compress {
        action.push_str(" (compressed)");
    }
    report.info(&action);

    let compress = program.compress && device.can_compress()?;
    let base = format!("slot_{}", program.slot);
    let ini = ini_file(&program, &name);
    report.debug(&format!("Created ini: {ini}"));

    let link = match &program.library {
        Some(library) => Some(upload_library(device, library, compress, report)?),
        None => None,
    };

    let timestamp = j2000_now();
    let ini_name = format!("{base}.{INI}");
    let ini_request = WriteRequest {
        name: &ini_name,
        vendor: Vendor::User,
        target: FileTransferTarget::Qspi,
        kind: INI,
        address: QSPI_ADDRESS,
        data: ini.as_bytes(),
        link: None,
        after: AfterUpload::DoNothing,
        timestamp,
    };

    let data = match compress {
        true => gzip(&program.data),
        false => program.data,
    };
    let bin_name = format!("{base}.{BIN}");
    let bin_request = WriteRequest {
        name: &bin_name,
        vendor: Vendor::User,
        target: FileTransferTarget::Qspi,
        kind: BIN,
        address: program.address,
        data: &data,
        link: link.as_deref().map(|link| (link, Vendor::Pros)),
        after: program.after,
        timestamp,
    };
    report.debug(&format!("Writing {ini_name} and {bin_name}"));

    match program.order {
        WriteOrder::StopThenIni => {
            device.load("", Vendor::User, false)?;
            device.write_file(&ini_request, &mut |done, total| {
                report.progress(INI_LABEL, done, total)
            })?;
            device.write_file(&bin_request, &mut |done, total| {
                report.progress(BIN_LABEL, done, total)
            })?;
        }
        WriteOrder::BinThenIni => {
            device.write_file(&bin_request, &mut |done, total| {
                report.progress(BIN_LABEL, done, total)
            })?;
            device.write_file(&ini_request, &mut |done, total| {
                report.progress(INI_LABEL, done, total)
            })?;
        }
    }
    report.info(&format!("Finished uploading {display} to V5"));
    Ok(())
}

fn upload_library(
    device: &mut Device,
    library: &Library,
    compress: bool,
    report: &mut dyn Reporter,
) -> Result<String> {
    let mut name = cold_hash(&library.templates);
    let cpu0 = device.system_status()?.cpu0_version;
    if cpu0 <= OLD_LINK_FIRMWARE {
        name.truncate(OLD_LINK_LIMIT);
    }
    let data = match compress {
        true => gzip(&library.data),
        false => library.data.clone(),
    };
    let crc = VEX_CRC32.checksum(&data);
    if let Some(info) = device.file_info(&name, Vendor::Pros)? {
        if info.size as usize == data.len() && info.crc == crc {
            if tail_matches(device, &name, info.address, info.size, &data) {
                report.info("Library is already onboard V5");
                return Ok(name);
            }
            report.warn("Library onboard is incomplete, uploading it again");
        } else {
            report.warn(&format!(
                "Library onboard doesn't match! Length was {} but expected {} CRC: was {:x} but expected {:x}",
                info.size,
                data.len(),
                info.crc,
                crc
            ));
        }
    }
    ensure_library_space(device, &name, Vendor::Pros, report)?;
    report.debug(&format!("Writing library {name}"));
    device.write_file(
        &WriteRequest {
            name: &name,
            vendor: Vendor::Pros,
            target: FileTransferTarget::Qspi,
            kind: BIN,
            address: library.address,
            data: &data,
            link: None,
            after: AfterUpload::DoNothing,
            timestamp: j2000_now(),
        },
        &mut |done, total| report.progress(LIBRARY_LABEL, done, total),
    )?;
    Ok(name)
}

fn tail_matches(device: &mut Device, name: &str, address: u32, size: u32, data: &[u8]) -> bool {
    match device.read_tail(name, Vendor::Pros, address, size, TAIL_CHECK_BYTES) {
        Ok((start, tail)) => data.get(start as usize..) == Some(tail.as_slice()),
        Err(_) => false,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Victim {
    Library(u8, String),
    Program(String),
}

fn ensure_library_space(
    device: &mut Device,
    name: &str,
    vendor: Vendor,
    report: &mut dyn Reporter,
) -> Result<()> {
    let target = (vendor.id(), name.to_owned());
    let mut unused: Vec<(u8, String)> = device
        .directory(vendor)?
        .into_iter()
        .map(|entry| (vendor.id(), entry.name))
        .filter(|library| *library != target)
        .collect();
    let mut used = vec![target.clone()];

    let mut programs = BTreeMap::new();
    for entry in device.directory(Vendor::User)? {
        if entry.kind != BIN {
            continue;
        }
        if let Some(info) = device.file_info(&entry.name, Vendor::User)? {
            programs.insert(entry.name, info);
        }
    }
    let mut usage: BTreeMap<(u8, String), Vec<String>> = BTreeMap::new();
    for (program, info) in &programs {
        usage
            .entry((info.linked_vendor, info.linked_name.clone()))
            .or_default()
            .push(program.clone());
    }

    let mut orphans = Vec::new();
    for (link, names) in &usage {
        if *link == target {
            orphans.extend(names.iter().cloned().map(Victim::Program));
        } else if link.0 != 0 {
            if let Some(position) = unused.iter().position(|library| library == link) {
                used.push(unused.remove(position));
            } else if exists(device, link)? {
                used.push(link.clone());
            } else {
                orphans.extend(names.iter().cloned().map(Victim::Program));
            }
        }
    }
    orphans.extend(
        unused
            .into_iter()
            .map(|(vid, name)| Victim::Library(vid, name)),
    );
    if !orphans.is_empty() {
        report.warn(&format!(
            "Removing {} orphaned file(s) ({})",
            orphans.len(),
            describe(&orphans)
        ));
        for victim in &orphans {
            erase(device, victim)?;
        }
    }

    if used.len() <= MAX_LIBRARIES {
        return Ok(());
    }
    let mut ages = Vec::new();
    for library in used.iter().filter(|library| **library != target) {
        let library_time = match vendor_from_id(library.0) {
            Some(vendor) => device
                .file_info(&library.1, vendor)?
                .map(|info| info.timestamp)
                .unwrap_or_default(),
            None => 0,
        };
        let newest = usage
            .get(library)
            .into_iter()
            .flatten()
            .filter_map(|program| programs.get(program).map(|info| info.timestamp))
            .fold(library_time, u32::max);
        ages.push((newest, library.clone()));
    }
    ages.sort();
    let mut evicted = Vec::new();
    for (_, library) in ages.into_iter().take(used.len() - MAX_LIBRARIES) {
        evicted.push(Victim::Library(library.0, library.1.clone()));
        evicted.extend(
            usage
                .get(&library)
                .into_iter()
                .flatten()
                .cloned()
                .map(Victim::Program),
        );
    }
    if report.confirm(
        &format!(
            "There are too many files on the V5. Remove these old files: {}?",
            describe(&evicted)
        ),
        true,
    ) {
        for victim in &evicted {
            erase(device, victim)?;
        }
    }
    Ok(())
}

fn exists(device: &mut Device, link: &(u8, String)) -> Result<bool> {
    match vendor_from_id(link.0) {
        Some(vendor) => Ok(device.file_info(&link.1, vendor)?.is_some()),
        None => Ok(true),
    }
}

fn erase(device: &mut Device, victim: &Victim) -> Result<()> {
    match victim {
        Victim::Library(vid, name) => match vendor_from_id(*vid) {
            Some(vendor) => device.erase(name, vendor, false),
            None => Ok(()),
        },
        Victim::Program(name) => device.erase(name, Vendor::User, true),
    }
}

fn describe(victims: &[Victim]) -> String {
    victims
        .iter()
        .map(|victim| match victim {
            Victim::Library(_, name) | Victim::Program(name) => name.as_str(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn cold_hash(templates: &[String]) -> String {
    let mut names: Vec<&String> = templates.iter().collect();
    names.sort_by_key(|name| name.chars().next());
    let listing = names
        .iter()
        .map(|name| python_repr(name))
        .collect::<Vec<_>>()
        .join(", ");
    let digest = Md5::digest(format!("[{listing}]").as_bytes());
    STANDARD_NO_PAD.encode(digest)
}

fn python_repr(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::new();
    out.push(quote);
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

fn ini_file(program: &Program, name: &str) -> String {
    let now = Local::now().naive_local();
    let mut sections: Vec<(String, Vec<(String, String)>)> = vec![
        (
            "project".to_owned(),
            vec![
                ("version".to_owned(), program.ide_version.clone()),
                ("ide".to_owned(), IDE.to_owned()),
            ],
        ),
        (
            "program".to_owned(),
            vec![
                (
                    "version".to_owned(),
                    program
                        .program_version
                        .clone()
                        .filter(|version| !version.is_empty())
                        .unwrap_or_else(|| DEFAULT_PROGRAM_VERSION.to_owned()),
                ),
                ("name".to_owned(), name.to_owned()),
                ("slot".to_owned(), (program.slot - 1).to_string()),
                ("icon".to_owned(), program.icon.clone()),
                ("description".to_owned(), program.description.clone()),
                ("date".to_owned(), iso_format(now)),
            ],
        ),
    ];
    for (section, values) in &program.ini_overrides {
        match sections.iter_mut().find(|(name, _)| name == section) {
            Some((_, existing)) => *existing = values.clone(),
            None => sections.push((section.clone(), values.clone())),
        }
    }
    let mut text = String::new();
    for (section, values) in sections {
        writeln!(text, "[{section}]").ok();
        for (key, value) in values {
            writeln!(text, "{key} = {value}").ok();
        }
        text.push('\n');
    }
    text
}

pub fn parse_ini(text: &str) -> BTreeMap<String, Vec<(String, String)>> {
    let mut sections: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    let mut current = None;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(section) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            current = Some(section.to_owned());
            sections.entry(section.to_owned()).or_default();
            continue;
        }
        let Some(section) = &current else { continue };
        let Some((key, value)) = line.split_once(['=', ':']) else {
            continue;
        };
        sections
            .entry(section.clone())
            .or_default()
            .push((key.trim().to_lowercase(), value.trim().to_owned()));
    }
    sections
}

fn iso_format(time: NaiveDateTime) -> String {
    match time.nanosecond() / 1000 {
        0 => time.format("%Y-%m-%dT%H:%M:%S").to_string(),
        micros => format!("{}.{micros:06}", time.format("%Y-%m-%dT%H:%M:%S")),
    }
}

pub fn local_stamp() -> String {
    Local::now().format(STAMP_FORMAT).to_string()
}

pub fn j2000_now() -> i32 {
    let now = Local::now().naive_local();
    (now - J2000.and_hms_opt(0, 0, 0).unwrap_or_default()).num_seconds() as i32
}

fn gzip(data: &[u8]) -> Vec<u8> {
    let mut encoder = GzBuilder::new()
        .mtime(0)
        .operating_system(GZIP_UNKNOWN_OS)
        .write(Vec::new(), Compression::best());
    encoder.write_all(data).ok();
    encoder.finish().unwrap_or_default()
}

fn truncate(text: &str, limit: usize) -> String {
    let mut end = text.len().min(limit);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}
