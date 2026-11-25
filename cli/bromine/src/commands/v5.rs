/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::fs;
use std::io::{self, Write};
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use bromine_serial::FileTransferTarget;
use bromine_serial::device::{
    AfterUpload, DirectoryEntry, SCREEN_HEIGHT, SCREEN_VISIBLE_WIDTH, Vendor, WriteRequest,
    vendor_from_id, vendor_name, version_string as version,
};
use flate2::Compression;
use flate2::Crc;
use flate2::write::ZlibEncoder;
use serde::Serialize;
use serde_json::json;

use crate::cli::{
    CaptureArgs, FileArgs, PortArg, ReadFileArgs, ReadVariableArgs, RmFileArgs, RmProgramArgs,
    RunArgs, SetVariableArgs, V5Command, Variable, VendorPortArgs, WriteFileArgs,
};
use crate::output::{Output, table};

use super::serial::{SerialReporter, open_system};

const STDOUT_PATH: &str = "-";
const PNG_EXTENSION: &str = ".png";
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];
const PNG_BIT_DEPTH: u8 = 8;
const PNG_RGB: u8 = 2;
const PNG_NO_FILTER: u8 = 0;
const RGB_BYTES: usize = 3;
const TEAM_NUMBER_LIMIT: usize = 7;
const ROBOT_NAME_LIMIT: usize = 16;
const DDR: &str = "ddr";
const TEAM_NUMBER_KEY: &str = "teamnumber";
const ROBOT_NAME_KEY: &str = "robotname";
const SLOT_PREFIX: &str = "slot_";
const BIN_SUFFIX: &str = ".bin";
const INI_SUFFIX: &str = ".ini";
const PROGRAM_SECTION: &str = "program";
const BIN: &str = "bin";

pub fn run(command: V5Command, out: &Output) -> Result<()> {
    match command {
        V5Command::Status(args) => status(args, out),
        V5Command::LsFiles(args) => ls_files(args, out),
        V5Command::LsPrograms(args) => ls_programs(args, out),
        V5Command::ReadFile(args) => read_file(args, out),
        V5Command::WriteFile(args) => write_file(args, out),
        V5Command::RmFile(args) => rm_file(args, out),
        V5Command::CatMetadata(args) => cat_metadata(args, out),
        V5Command::RmProgram(args) => rm_program(args, out),
        V5Command::RmAll(args) => rm_all(args, out),
        V5Command::Run(args) => run_program(args, out),
        V5Command::Stop(args) => stop(args, out),
        V5Command::Capture(args) => capture(args, out),
        V5Command::SetVariable(args) => set_variable(args, out),
        V5Command::ReadVariable(args) => read_variable(args, out),
    }
}

fn vendor(id: u8) -> Result<Vendor> {
    vendor_from_id(id).ok_or_else(|| anyhow!("unknown vendor id {id}"))
}

#[derive(Serialize)]
struct Status {
    port: String,
    system_version: Option<String>,
    cpu0_version: String,
    cpu1_version: String,
    touch_version: String,
    system_id: Option<u32>,
    team_number: Option<String>,
    robot_name: Option<String>,
}

fn status(args: PortArg, out: &Output) -> Result<()> {
    let mut device = open_system(args.port.as_deref(), out)?;
    let status = device.system_status()?;
    let report = Status {
        port: device.port().to_owned(),
        system_version: status.system_version.as_ref().map(version),
        cpu0_version: version(&status.cpu0_version),
        cpu1_version: version(&status.cpu1_version),
        touch_version: version(&status.touch_version),
        system_id: status.details.map(|details| details.ssn),
        team_number: device.kv_read(TEAM_NUMBER_KEY).ok(),
        robot_name: device.kv_read(ROBOT_NAME_KEY).ok(),
    };
    out.result("status", &report, || {
        format!(
            "Connected to V5 on {}\nSystem version: {}\nCPU0 F/W version: {}\nCPU1 SDK version: {}\nSystem ID: {}",
            report.port,
            report.system_version.as_deref().unwrap_or("None"),
            report.cpu0_version,
            report.cpu1_version,
            report
                .system_id
                .map_or_else(|| "None".to_owned(), |id| format!("0x{id:x}")),
        )
    });
    Ok(())
}

#[derive(Serialize)]
struct FileEntry {
    idx: u8,
    filename: String,
    size: u32,
    addr: u32,
    crc: u32,
    #[serde(rename = "type")]
    kind: String,
    timestamp: Option<i32>,
}

impl From<DirectoryEntry> for FileEntry {
    fn from(entry: DirectoryEntry) -> Self {
        Self {
            idx: entry.index,
            filename: entry.name,
            size: entry.size,
            addr: entry.address,
            crc: entry.crc,
            kind: entry.kind,
            timestamp: entry.timestamp,
        }
    }
}

fn ls_files(args: VendorPortArgs, out: &Output) -> Result<()> {
    let mut device = open_system(args.port.as_deref(), out)?;
    let files: Vec<FileEntry> = device
        .directory(vendor(args.vid)?)?
        .into_iter()
        .map(FileEntry::from)
        .collect();
    out.result("ls-files", &files, || {
        let rows: Vec<Vec<String>> = files
            .iter()
            .map(|f| {
                vec![
                    f.filename.clone(),
                    f.kind.clone(),
                    f.size.to_string(),
                    format!("0x{:08x}", f.addr),
                    format!("0x{:08x}", f.crc),
                ]
            })
            .collect();
        table(&["Name", "Type", "Size", "Address", "CRC"], &rows)
    });
    Ok(())
}

#[derive(Serialize)]
struct ProgramEntry {
    slot: u32,
    name: String,
    description: String,
    icon: String,
    date: String,
    size: u32,
    timestamp: Option<i32>,
}

fn slot_of(file_name: &str) -> Option<u32> {
    file_name
        .strip_prefix(SLOT_PREFIX)?
        .strip_suffix(BIN_SUFFIX)?
        .parse()
        .ok()
}

fn ls_programs(args: PortArg, out: &Output) -> Result<()> {
    let mut device = open_system(args.port.as_deref(), out)?;
    let files = device.directory(Vendor::User)?;
    let mut programs = Vec::new();
    for file in &files {
        let Some(slot) = slot_of(&file.name) else {
            continue;
        };
        let ini_name = format!("{SLOT_PREFIX}{slot}{INI_SUFFIX}");
        let fields = match files.iter().any(|f| f.name == ini_name) {
            true => {
                let data = device.read_file(
                    &ini_name,
                    Vendor::User,
                    FileTransferTarget::Qspi,
                    None,
                    None,
                    &mut |_, _| {},
                )?;
                bromine_serial::upload::parse_ini(&String::from_utf8_lossy(&data))
                    .remove(PROGRAM_SECTION)
                    .unwrap_or_default()
            }
            false => Vec::new(),
        };
        let field = |key: &str| {
            fields
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.clone())
                .unwrap_or_default()
        };
        programs.push(ProgramEntry {
            slot,
            name: field("name"),
            description: field("description"),
            icon: field("icon"),
            date: field("date"),
            size: file.size,
            timestamp: file.timestamp,
        });
    }
    programs.sort_by_key(|program| program.slot);
    out.result("ls-programs", &programs, || {
        let rows: Vec<Vec<String>> = programs
            .iter()
            .map(|p| {
                vec![
                    p.slot.to_string(),
                    p.name.clone(),
                    p.description.clone(),
                    p.size.to_string(),
                ]
            })
            .collect();
        table(&["Slot", "Name", "Description", "Size"], &rows)
    });
    Ok(())
}

fn read_file(args: ReadFileArgs, out: &Output) -> Result<()> {
    let mut device = open_system(args.port.as_deref(), out)?;
    let target = match args.source.as_str() {
        DDR => FileTransferTarget::Ddr,
        _ => FileTransferTarget::Qspi,
    };
    let mut reporter = SerialReporter::new(out);
    let label = format!("Downloading {}", args.file_name);
    let data = device.read_file(
        &args.file_name,
        vendor(args.vid)?,
        target,
        None,
        None,
        &mut |done, total| bromine_serial::Reporter::progress(&mut reporter, &label, done, total),
    )?;
    drop(reporter);
    match &args.outfile {
        Some(path) => fs::write(path, &data).with_context(|| format!("writing {}", path.display())),
        None => {
            let mut stdout = io::stdout().lock();
            stdout.write_all(&data).context("writing to stdout")?;
            stdout.flush().context("writing to stdout")
        }
    }
}

fn write_file(args: WriteFileArgs, out: &Output) -> Result<()> {
    let data = fs::read(&args.file).with_context(|| format!("reading {}", args.file.display()))?;
    let remote = args.remote_file.clone().unwrap_or_else(|| {
        args.file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    });
    let mut device = open_system(args.port.as_deref(), out)?;
    let mut reporter = SerialReporter::new(out);
    let label = format!("Uploading {remote}");
    device.write_file(
        &WriteRequest {
            name: &remote,
            vendor: vendor(args.vid)?,
            target: match args.target.as_str() {
                DDR => FileTransferTarget::Ddr,
                _ => FileTransferTarget::Qspi,
            },
            kind: BIN,
            address: args.addr,
            data: &data,
            link: None,
            after: match args.run_after && !args.no_run_after {
                true => AfterUpload::RunProgram,
                false => AfterUpload::DoNothing,
            },
            timestamp: bromine_serial::upload::j2000_now(),
        },
        &mut |done, total| bromine_serial::Reporter::progress(&mut reporter, &label, done, total),
    )?;
    Ok(())
}

fn rm_file(args: RmFileArgs, out: &Output) -> Result<()> {
    let mut device = open_system(args.port.as_deref(), out)?;
    device.erase(&args.file_name, vendor(args.vid)?, args.erase_all)
}

#[derive(Serialize)]
struct Metadata {
    linked_vid: u8,
    size: u32,
    addr: u32,
    crc: u32,
    #[serde(rename = "type")]
    kind: String,
    timestamp: u32,
    version: u32,
    linked_filename: String,
}

fn cat_metadata(args: FileArgs, out: &Output) -> Result<()> {
    let mut device = open_system(args.port.as_deref(), out)?;
    let info = device
        .file_info(&args.file_name, vendor(args.vid)?)?
        .ok_or_else(|| anyhow!("{} does not exist on the V5", args.file_name))?;
    let metadata = Metadata {
        linked_vid: info.linked_vendor,
        size: info.size,
        addr: info.address,
        crc: info.crc,
        kind: info.kind,
        timestamp: info.timestamp,
        version: info.version,
        linked_filename: info.linked_name,
    };
    out.result("cat-metadata", &metadata, || {
        format!(
            "Type: {}\nSize: {}\nAddress: 0x{:08x}\nCRC: 0x{:08x}\nTimestamp: {}\nVersion: 0x{:08x}\nLinked file: {}",
            metadata.kind,
            metadata.size,
            metadata.addr,
            metadata.crc,
            metadata.timestamp,
            metadata.version,
            match metadata.linked_vid {
                0 => "None".to_owned(),
                vid => format!("{} ({})", metadata.linked_filename, vendor_name(vid)),
            }
        )
    });
    Ok(())
}

fn rm_program(args: RmProgramArgs, out: &Output) -> Result<()> {
    let mut device = open_system(args.port.as_deref(), out)?;
    let vendor = vendor(args.vid)?;
    device.erase(&format!("slot_{}.ini", args.slot), vendor, false)?;
    device.erase(&format!("slot_{}.bin", args.slot), vendor, false)
}

fn rm_all(args: VendorPortArgs, out: &Output) -> Result<()> {
    let mut device = open_system(args.port.as_deref(), out)?;
    let vendor = vendor(args.vid)?;
    let files = device.directory(vendor)?;
    for file in files {
        device.erase(&file.name, vendor, false)?;
    }
    Ok(())
}

fn run_program(args: RunArgs, out: &Output) -> Result<()> {
    let mut device = open_system(args.port.as_deref(), out)?;
    device.load(&format!("slot_{}.bin", args.slot), Vendor::User, true)
}

fn stop(args: PortArg, out: &Output) -> Result<()> {
    let mut device = open_system(args.port.as_deref(), out)?;
    device.load("", Vendor::User, false)
}

fn capture(args: CaptureArgs, out: &Output) -> Result<()> {
    let target = match args.file_name.as_deref() {
        Some(STDOUT_PATH) => None,
        Some(name) if name.ends_with(PNG_EXTENSION) => Some(name.to_owned()),
        Some(name) => Some(format!("{name}{PNG_EXTENSION}")),
        None => Some(format!(
            "{}_{SCREEN_VISIBLE_WIDTH}x{SCREEN_HEIGHT}_pros_capture{PNG_EXTENSION}",
            bromine_serial::upload::local_stamp()
        )),
    };
    if let Some(name) = &target
        && !args.force
        && Path::new(name).exists()
    {
        bail!(
            "{name} already exists. Refusing to overwrite! Re-run this command with the --force argument to overwrite existing files."
        );
    }
    let mut device = open_system(args.port.as_deref(), out)?;
    let mut reporter = SerialReporter::new(out);
    let label = "Capturing screen";
    let rgb = device.capture_screen(&mut |done, total| {
        bromine_serial::Reporter::progress(&mut reporter, label, done, total)
    })?;
    drop(reporter);
    let png = encode_png(&rgb, SCREEN_VISIBLE_WIDTH, SCREEN_HEIGHT)?;
    match target {
        None => {
            let mut stdout = io::stdout().lock();
            stdout.write_all(&png).context("writing to stdout")?;
            stdout.flush().context("writing to stdout")
        }
        Some(name) => {
            fs::write(&name, &png).with_context(|| format!("writing {name}"))?;
            out.result("capture", &json!({ "file": name }), || {
                format!("Saved screen capture to {name}")
            });
            Ok(())
        }
    }
}

fn encode_png(rgb: &[u8], width: usize, height: usize) -> Result<Vec<u8>> {
    let mut raw = Vec::with_capacity((width * RGB_BYTES + 1) * height);
    for row in rgb.chunks_exact(width * RGB_BYTES) {
        raw.push(PNG_NO_FILTER);
        raw.extend_from_slice(row);
    }
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&raw)?;
    let compressed = encoder.finish()?;

    let mut header = Vec::new();
    header.extend_from_slice(&(width as u32).to_be_bytes());
    header.extend_from_slice(&(height as u32).to_be_bytes());
    header.extend_from_slice(&[PNG_BIT_DEPTH, PNG_RGB, 0, 0, 0]);

    let mut png = PNG_SIGNATURE.to_vec();
    chunk(&mut png, b"IHDR", &header);
    chunk(&mut png, b"IDAT", &compressed);
    chunk(&mut png, b"IEND", &[]);
    Ok(png)
}

fn chunk(png: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    png.extend_from_slice(&(data.len() as u32).to_be_bytes());
    png.extend_from_slice(kind);
    png.extend_from_slice(data);
    let mut crc = Crc::new();
    crc.update(kind);
    crc.update(data);
    png.extend_from_slice(&crc.sum().to_be_bytes());
}

fn variable_name(variable: Variable) -> (&'static str, usize) {
    match variable {
        Variable::TeamNumber => (TEAM_NUMBER_KEY, TEAM_NUMBER_LIMIT),
        Variable::RobotName => (ROBOT_NAME_KEY, ROBOT_NAME_LIMIT),
    }
}

fn set_variable(args: SetVariableArgs, out: &Output) -> Result<()> {
    let (key, limit) = variable_name(args.variable);
    let mut value = args.value.clone();
    if value.chars().count() > limit {
        out.info(&format!(
            "Truncating input to meet maximum value length ({limit} characters)."
        ));
        value = value.chars().take(limit).collect();
    }
    let mut device = open_system(args.port.as_deref(), out)?;
    device.kv_write(key, &value)?;
    out.result(
        "set-variable",
        &json!({ "variable": key, "value": value }),
        || format!("Value of '{key}' set to : {value}"),
    );
    Ok(())
}

fn read_variable(args: ReadVariableArgs, out: &Output) -> Result<()> {
    let (key, _) = variable_name(args.variable);
    let mut device = open_system(args.port.as_deref(), out)?;
    let value = device.kv_read(key)?;
    out.result(
        "read-variable",
        &json!({ "variable": key, "value": value }),
        || format!("Value of '{key}' is : {value}"),
    );
    Ok(())
}
