/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

#![cfg(target_os = "linux")]

mod brain;

use std::io::Read;
use std::time::{Duration, Instant};

use brain::Brain;
use bromine_serial::device::{
    AfterUpload, Device, QSPI_ADDRESS, SCREEN_HEIGHT, SCREEN_VISIBLE_WIDTH, SCREEN_WIDTH, Vendor,
};
use bromine_serial::stream::UserPort;
use bromine_serial::upload::{
    DEFAULT_DESCRIPTION, DEFAULT_ICON, HOT_ADDRESS, Library, Program, WriteOrder, cold_hash,
    parse_ini, upload,
};
use bromine_serial::{FileTransferTarget, Reporter};
use flate2::read::GzDecoder;
use vex_v5_serial::protocol::cdc2::ecmds::{
    FILE_ERASE, FILE_EXIT, FILE_INIT, FILE_LINK, FILE_WRITE,
};

const USER: u8 = 1;
const PROS: u8 = 24;
const PIT: u8 = 0;
const DOWNLOAD: u8 = 1;
const SILENCE_LIMIT: Duration = Duration::from_secs(5);
const LIBRARY_NAMES: [&str; 3] = ["LemLib", "kernel", "liblvgl"];

#[derive(Default)]
struct Log {
    messages: Vec<String>,
    warnings: Vec<String>,
    questions: usize,
    last_progress: Option<(u64, u64)>,
}

impl Reporter for Log {
    fn debug(&mut self, _text: &str) {}

    fn info(&mut self, text: &str) {
        self.messages.push(text.to_owned());
    }

    fn warn(&mut self, text: &str) {
        self.warnings.push(text.to_owned());
    }

    fn confirm(&mut self, _question: &str, default: bool) -> bool {
        self.questions += 1;
        default
    }

    fn progress(&mut self, _task: &str, done: u64, total: u64) {
        assert!(done <= total);
        self.last_progress = Some((done, total));
    }
}

fn noise(length: usize) -> Vec<u8> {
    (0..length as u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
        .collect()
}

fn monolith(data: Vec<u8>) -> Program {
    Program {
        name: "Match robot".to_owned(),
        file_name: None,
        slot: 3,
        data,
        address: QSPI_ADDRESS,
        library: None,
        icon: DEFAULT_ICON.to_owned(),
        description: DEFAULT_DESCRIPTION.to_owned(),
        ide_version: "4.2.3".to_owned(),
        program_version: None,
        ini_overrides: Default::default(),
        after: AfterUpload::RunProgram,
        compress: false,
        order: WriteOrder::StopThenIni,
    }
}

fn hot_cold(library: &[u8]) -> Program {
    Program {
        address: HOT_ADDRESS,
        library: Some(Library {
            data: library.to_vec(),
            templates: LIBRARY_NAMES.map(str::to_owned).to_vec(),
            address: QSPI_ADDRESS,
        }),
        ..monolith(noise(3001))
    }
}

fn send(brain: &Brain, program: Program) -> (anyhow::Result<()>, Log) {
    let mut log = Log::default();
    let mut device = Device::open(brain.port()).unwrap();
    let outcome = upload(&mut device, program, &mut log);
    (outcome, log)
}

fn names(brain: &Brain) -> Vec<String> {
    brain
        .state()
        .files
        .keys()
        .map(|key| key.1.clone())
        .collect()
}

#[test]
fn a_monolith_arrives_intact() {
    for length in [1, 3, 4, 4095, 4096, 4097, 50_003] {
        let brain = Brain::new();
        let data = noise(length);
        let (outcome, log) = send(&brain, monolith(data.clone()));
        outcome.unwrap();
        let state = brain.state();
        let program = &state.files[&(USER, "slot_3.bin".to_owned())];
        assert_eq!(program.data, data, "{length}");
        assert_eq!(program.address, QSPI_ADDRESS);
        assert_eq!(program.kind, b"bin\0");
        assert_eq!(program.link, None);
        assert_eq!(state.loads, [(128, String::new())]);
        assert_eq!(state.exits, [0, 1]);
        assert!(state.channels.is_empty());
        assert_eq!(log.last_progress, Some((length as u64, length as u64)));
        let ini = &state.files[&(USER, "slot_3.ini".to_owned())];
        let sections = parse_ini(std::str::from_utf8(&ini.data).unwrap());
        let value = |key: &str| {
            let found = sections["program"].iter().find(|(name, _)| name == key);
            found.map(|(_, value)| value.as_str())
        };
        assert_eq!(value("name"), Some("Match robot"));
        assert_eq!(value("slot"), Some("2"));
        assert_eq!(value("icon"), Some(DEFAULT_ICON));
    }
}

#[test]
fn compressed_programs_unpack_to_the_original() {
    let brain = Brain::new();
    let data = vec![7; 100_000];
    let program = Program {
        compress: true,
        ..monolith(data.clone())
    };
    send(&brain, program).0.unwrap();
    let state = brain.state();
    let stored = &state.files[&(USER, "slot_3.bin".to_owned())].data;
    assert!(stored.len() < data.len() / 10);
    let mut unpacked = Vec::new();
    GzDecoder::new(stored.as_slice())
        .read_to_end(&mut unpacked)
        .unwrap();
    assert!(unpacked == data);
}

#[test]
fn old_firmware_gets_uncompressed_programs() {
    let brain = Brain::new();
    brain.state().system = [1, 0, 4, 0];
    let data = vec![7; 1000];
    let program = Program {
        compress: true,
        ..monolith(data.clone())
    };
    send(&brain, program).0.unwrap();
    assert!(brain.state().files[&(USER, "slot_3.bin".to_owned())].data == data);
}

#[test]
fn small_windows_are_respected() {
    let brain = Brain::new();
    brain.state().window = 242;
    let data = noise(5000);
    send(&brain, monolith(data.clone())).0.unwrap();
    assert!(brain.state().files[&(USER, "slot_3.bin".to_owned())].data == data);
}

#[test]
fn a_library_is_sent_once_and_again_when_damaged() {
    let brain = Brain::new();
    let library = noise(20_001);
    let name = cold_hash(&LIBRARY_NAMES.map(str::to_owned));
    let key = (PROS, name.clone());
    send(&brain, hot_cold(&library)).0.unwrap();
    {
        let state = brain.state();
        assert!(state.files[&key].data == library);
        let hot = &state.files[&(USER, "slot_3.bin".to_owned())];
        assert_eq!(hot.address, HOT_ADDRESS);
        assert_eq!(hot.link, Some((PROS, name.clone())));
    }

    let writes = brain.state().count(FILE_WRITE);
    let (outcome, log) = send(&brain, hot_cold(&library));
    outcome.unwrap();
    assert!(log.messages.iter().any(|m| m.contains("already onboard")));
    assert_eq!(brain.state().count(FILE_WRITE) - writes, 2);

    brain.state().files.get_mut(&key).unwrap().data[20_000] ^= 1;
    let (outcome, log) = send(&brain, hot_cold(&library));
    outcome.unwrap();
    assert!(log.warnings.iter().any(|m| m.contains("incomplete")));
    assert!(brain.state().files[&key].data == library);

    let changed = noise(20_005);
    let (outcome, log) = send(&brain, hot_cold(&changed));
    outcome.unwrap();
    assert!(log.warnings.iter().any(|m| m.contains("doesn't match")));
    assert!(brain.state().files[&key].data == changed);
}

#[test]
fn old_firmware_gets_a_short_link_name() {
    let brain = Brain::new();
    brain.state().cpu0 = [1, 0, 0, 27];
    send(&brain, hot_cold(&noise(100))).0.unwrap();
    let name = cold_hash(&LIBRARY_NAMES.map(str::to_owned))[..17].to_owned();
    assert!(brain.state().files.contains_key(&(PROS, name)));
}

#[test]
fn only_unused_and_oldest_libraries_are_removed() {
    let brain = Brain::new();
    for (name, timestamp) in [("old", 10), ("middle", 20), ("new", 30)] {
        brain.add(PROS, name, b"library", timestamp, None);
        brain.add(USER, &format!("{name}.bin"), b"hot", timestamp, Some(name));
    }
    brain.add(PROS, "unused", b"library", 40, None);
    brain.add(USER, "orphan.bin", b"hot", 50, Some("gone"));
    brain.add(USER, "monolith.bin", b"mono", 1, None);
    let (outcome, log) = send(&brain, hot_cold(&noise(100)));
    outcome.unwrap();
    assert_eq!(log.questions, 1);
    let left = names(&brain);
    for name in ["unused", "orphan.bin", "old", "old.bin"] {
        assert!(!left.contains(&name.to_owned()), "{name} was kept");
    }
    for name in [
        "middle",
        "middle.bin",
        "new",
        "new.bin",
        "monolith.bin",
        "slot_3.bin",
    ] {
        assert!(left.contains(&name.to_owned()), "{name} was removed");
    }
}

#[test]
fn lost_replies_are_retried() {
    let brain = Brain::new();
    brain.state().lost_replies = vec![(FILE_INIT, 1), (FILE_LINK, 1), (FILE_WRITE, 3)];
    let library = noise(9000);
    send(&brain, hot_cold(&library)).0.unwrap();
    let state = brain.state();
    let name = cold_hash(&LIBRARY_NAMES.map(str::to_owned));
    assert!(state.files[&(PROS, name)].data == library);
    assert!(state.files[&(USER, "slot_3.bin".to_owned())].data == noise(3001));
}

#[test]
fn a_refused_write_fails_and_leaves_no_partial_program() {
    let brain = Brain::new();
    brain.state().refused = Some((FILE_WRITE, 3));
    let (outcome, _) = send(&brain, monolith(noise(20_000)));
    assert!(outcome.unwrap_err().to_string().contains("refused"));
    assert!(brain.state().count(FILE_ERASE) >= 1);
    assert!(!names(&brain).contains(&"slot_3.bin".to_owned()));
}

#[test]
fn a_silent_brain_is_an_error_not_a_hang() {
    let brain = Brain::new();
    brain.state().silent = true;
    let start = Instant::now();
    let (outcome, _) = send(&brain, monolith(noise(10)));
    assert!(outcome.is_err());
    assert!(start.elapsed() < SILENCE_LIMIT, "{:?}", start.elapsed());
}

#[test]
fn the_radio_returns_to_the_pit_channel() {
    for refused in [None, Some((FILE_WRITE, 2)), Some((FILE_EXIT, 1))] {
        let brain = Brain::new();
        brain.state().controller = true;
        brain.state().refused = refused;
        let (outcome, _) = send(&brain, monolith(noise(5000)));
        assert_eq!(outcome.is_ok(), refused.is_none());
        assert_eq!(brain.state().channels, [DOWNLOAD, PIT], "{refused:?}");
    }
}

#[test]
fn files_read_back_and_erase() {
    let brain = Brain::new();
    let data = noise(9001);
    brain.add(USER, "log.txt", &data, 5, None);
    brain.add(USER, "other.bin", b"x", 6, Some("library"));
    let mut device = Device::open(brain.port()).unwrap();
    let read = device
        .read_file(
            "log.txt",
            Vendor::User,
            FileTransferTarget::Qspi,
            None,
            None,
            &mut |_, _| {},
        )
        .unwrap();
    assert!(read == data);
    let (start, tail) = device
        .read_tail("log.txt", Vendor::User, QSPI_ADDRESS, 9001, 512)
        .unwrap();
    assert!(tail == data[start as usize..]);
    let listing = device.directory(Vendor::User).unwrap();
    let entries: Vec<_> = listing
        .iter()
        .map(|e| (e.name.as_str(), e.size, e.kind.as_str(), e.timestamp))
        .collect();
    assert_eq!(
        entries,
        [
            ("log.txt", 9001, "bin", Some(5)),
            ("other.bin", 1, "bin", Some(6))
        ]
    );
    let info = device
        .file_info("other.bin", Vendor::User)
        .unwrap()
        .unwrap();
    assert_eq!(
        (info.linked_vendor, info.linked_name.as_str()),
        (PROS, "library")
    );
    assert_eq!(device.file_info("missing", Vendor::User).unwrap(), None);
    device.erase("log.txt", Vendor::User, false).unwrap();
    assert_eq!(names(&brain), ["other.bin"]);
}

#[test]
fn the_screen_is_cropped_and_converted() {
    let brain = Brain::new();
    brain.state().screen = (0..SCREEN_WIDTH * SCREEN_HEIGHT)
        .flat_map(|i| (i as u32).to_le_bytes())
        .collect();
    let mut device = Device::open(brain.port()).unwrap();
    let image = device.capture_screen(&mut |_, _| {}).unwrap();
    assert_eq!(image.len(), SCREEN_VISIBLE_WIDTH * SCREEN_HEIGHT * 3);
    for (x, y) in [(0, 0), (479, 0), (0, 1), (300, 200), (479, 271)] {
        let at = (y * SCREEN_VISIBLE_WIDTH + x) * 3;
        let expected = ((y * SCREEN_WIDTH + x) as u32).to_be_bytes();
        assert_eq!(image[at..at + 3], expected[1..], "{x} {y}");
    }
}

#[test]
fn stored_values_round_trip() {
    let brain = Brain::new();
    let mut device = Device::open(brain.port()).unwrap();
    device.kv_write("teamnumber", "1234A").unwrap();
    assert_eq!(device.kv_read("teamnumber").unwrap(), "1234A");
    assert!(device.kv_write(&"k".repeat(32), "v").is_err());
    assert!(device.kv_write("key", &"v".repeat(256)).is_err());
}

#[test]
fn the_wireless_terminal_carries_every_byte() {
    let brain = Brain::new();
    brain.state().controller = true;
    let output = noise(1000);
    let input = noise(777);
    brain.state().output = output.clone();
    let mut port = UserPort::open_wireless(brain.port(), |_| {}).unwrap();
    let mut read = Vec::new();
    while read.len() < output.len() {
        let bytes = port.read().unwrap();
        assert!(!bytes.is_empty());
        read.extend(bytes);
    }
    assert!(read == output);
    assert!(port.read().unwrap().is_empty());
    port.write(&input).unwrap();
    assert!(brain.state().input == input);
    drop(port);
    assert_eq!(brain.state().channels, [DOWNLOAD, PIT]);
}
