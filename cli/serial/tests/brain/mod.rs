/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::io::{ErrorKind, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serialport::{SerialPort, TTYPort};
use vex_v5_serial::protocol::VEX_CRC32;
use vex_v5_serial::protocol::cdc::cmds::{SYSTEM_VERSION, USER_CDC};
use vex_v5_serial::protocol::cdc2::ecmds::{
    FILE_CTRL, FILE_DIR, FILE_DIR_ENTRY, FILE_ERASE, FILE_EXIT, FILE_GET_INFO, FILE_INIT,
    FILE_LINK, FILE_LOAD, FILE_READ, FILE_WRITE, SYS_KV_LOAD, SYS_KV_SAVE, SYS_SCREEN_CAP,
    SYS_STATUS, USER_READ,
};

const COMMAND_HEADER: [u8; 4] = [0xc9, 0x36, 0xb8, 0x47];
const REPLY_HEADER: [u8; 2] = [0xaa, 0x55];
const WIDE: u8 = 0x80;
const ACK: u8 = 0x76;
const NACK: u8 = 0xff;
const NACK_CRC: u8 = 0xce;
const NACK_PROGRAM_CRC: u8 = 0xd2;
const NACK_UNINITIALIZED: u8 = 0xd4;
const NACK_ALIGNMENT: u8 = 0xd6;
const NACK_ADDRESS: u8 = 0xd7;
const NACK_INCOMPLETE: u8 = 0xd8;
const WRITE: u8 = 1;
const CBUF: u8 = 2;
const WORD: usize = 4;
const BRAIN: u8 = 0x10;
const CONTROLLER: u8 = 0x11;
const CONNECTED: u8 = 1 << 1;
const READ_CHANNEL: u8 = 1;
const POLL: Duration = Duration::from_millis(5);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct File {
    pub data: Vec<u8>,
    pub address: u32,
    pub crc: u32,
    pub kind: Vec<u8>,
    pub timestamp: u32,
    pub link: Option<(u8, String)>,
}

#[derive(Clone, Debug, Default)]
struct Transfer {
    key: (u8, String),
    file: File,
    received: Vec<bool>,
}

#[derive(Debug, Default)]
pub struct State {
    pub files: BTreeMap<(u8, String), File>,
    pub cpu0: [u8; 4],
    pub system: [u8; 4],
    pub controller: bool,
    pub window: u16,
    pub silent: bool,
    pub lost_replies: Vec<(u8, usize)>,
    pub refused: Option<(u8, usize)>,
    pub commands: Vec<u8>,
    pub channels: Vec<u8>,
    pub exits: Vec<u8>,
    pub loads: Vec<(u8, String)>,
    pub values: BTreeMap<String, String>,
    pub output: Vec<u8>,
    pub input: Vec<u8>,
    pub screen: Vec<u8>,
    transfer: Option<Transfer>,
    reading: Option<Vec<u8>>,
    read_address: u32,
}

impl State {
    pub fn count(&self, command: u8) -> usize {
        self.commands.iter().filter(|c| **c == command).count()
    }
}

pub struct Brain {
    state: Arc<Mutex<State>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    port: String,
    _device: TTYPort,
}

impl Brain {
    pub fn new() -> Self {
        let (mut host, device) = TTYPort::pair().unwrap();
        host.set_timeout(POLL).unwrap();
        let port = device.name().unwrap();
        let state = Arc::new(Mutex::new(State {
            cpu0: [1, 1, 5, 0],
            system: [1, 1, 5, 0],
            window: 4096,
            ..State::default()
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = thread::spawn({
            let (state, stop) = (state.clone(), stop.clone());
            move || serve(host, &state, &stop)
        });
        Self {
            state,
            stop,
            thread: Some(thread),
            port,
            _device: device,
        }
    }

    pub fn port(&self) -> &str {
        &self.port
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    pub fn add(&self, vendor: u8, name: &str, data: &[u8], timestamp: u32, link: Option<&str>) {
        self.state().files.insert(
            (vendor, name.to_owned()),
            File {
                data: data.to_vec(),
                address: 0x0380_0000,
                crc: VEX_CRC32.checksum(data),
                kind: b"bin\0".to_vec(),
                timestamp,
                link: link.map(|link| (24, link.to_owned())),
            },
        );
    }
}

impl Drop for Brain {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if self.thread.take().unwrap().join().is_err() && !thread::panicking() {
            panic!("the brain rejected a packet");
        }
    }
}

fn serve(mut host: TTYPort, state: &Mutex<State>, stop: &AtomicBool) {
    let mut pending = Vec::new();
    let mut buffer = [0; 8192];
    while !stop.load(Ordering::Relaxed) {
        match host.read(&mut buffer) {
            Ok(count) => pending.extend_from_slice(&buffer[..count]),
            Err(error) if error.kind() == ErrorKind::TimedOut => {}
            Err(_) => thread::sleep(POLL),
        }
        while let Some((length, reply)) = handle(&pending, &mut state.lock().unwrap()) {
            pending.drain(..length);
            if let Some(reply) = reply {
                host.write_all(&reply).unwrap();
            }
        }
    }
}

fn handle(bytes: &[u8], state: &mut State) -> Option<(usize, Option<Vec<u8>>)> {
    if bytes.len() <= COMMAND_HEADER.len() {
        return None;
    }
    assert_eq!(bytes[..COMMAND_HEADER.len()], COMMAND_HEADER);
    let command = bytes[4];
    if command == SYSTEM_VERSION {
        let product = if state.controller { CONTROLLER } else { BRAIN };
        let flags = if state.controller { CONNECTED } else { 0 };
        let mut body = state.system.to_vec();
        body.extend([0, product, flags, 0]);
        return Some((5, (!state.silent).then(|| frame(command, &body))));
    }
    assert_eq!(command, USER_CDC);
    let first = *bytes.get(6)?;
    let (start, size) = if first & WIDE != 0 {
        let low = *bytes.get(7)?;
        (8, usize::from(first & !WIDE) << 8 | usize::from(low))
    } else {
        (7, usize::from(first))
    };
    let end = start + size;
    let crc = bytes.get(end..end + 2)?;
    let extended = bytes[5];
    state.commands.push(extended);
    let seen = state.count(extended);
    let body = if crc != crc16(&bytes[..end]).to_be_bytes() {
        vec![NACK_CRC]
    } else if state.refused == Some((extended, seen)) {
        vec![NACK]
    } else {
        respond(extended, &bytes[start..end], state).unwrap_or_else(|nack| vec![nack])
    };
    let lost = state.silent || state.lost_replies.contains(&(extended, seen));
    let mut payload = vec![extended];
    payload.extend(body);
    Some((end + 2, (!lost).then(|| checked_frame(&payload))))
}

fn respond(command: u8, body: &[u8], state: &mut State) -> Result<Vec<u8>, u8> {
    let mut reply = vec![ACK];
    match command {
        SYS_STATUS => {
            reply.push(0);
            for version in [state.system, state.cpu0, state.cpu0, [0; 4]] {
                reply.extend(version);
            }
        }
        FILE_CTRL => state.channels.push(body[1]),
        FILE_LOAD => state.loads.push((body[1], text(&body[2..]))),
        FILE_INIT => begin(body, state, &mut reply)?,
        FILE_LINK => {
            let transfer = state.transfer.as_mut().ok_or(NACK_UNINITIALIZED)?;
            transfer.file.link = Some((body[0], text(&body[2..])));
        }
        FILE_WRITE => {
            let transfer = state.transfer.as_mut().ok_or(NACK_UNINITIALIZED)?;
            let data = &body[WORD..];
            if !data.len().is_multiple_of(WORD) || data.len() > usize::from(state.window) {
                return Err(NACK_ALIGNMENT);
            }
            let start = word(body, 0)
                .checked_sub(transfer.file.address)
                .ok_or(NACK_ADDRESS)? as usize;
            for (index, byte) in data.iter().enumerate() {
                if let Some(slot) = transfer.file.data.get_mut(start + index) {
                    *slot = *byte;
                    transfer.received[start + index] = true;
                }
            }
        }
        FILE_READ => {
            let data = state.reading.as_ref().ok_or(NACK_UNINITIALIZED)?;
            let start = word(body, 0)
                .checked_sub(state.read_address)
                .ok_or(NACK_ADDRESS)? as usize;
            let size = usize::from(u16::from_le_bytes([body[4], body[5]]));
            if !size.is_multiple_of(WORD) || !start.is_multiple_of(WORD) {
                return Err(NACK_ALIGNMENT);
            }
            reply.clear();
            reply.extend(&body[..WORD]);
            reply.extend((start..start + size).map(|i| data.get(i).copied().unwrap_or_default()));
        }
        FILE_EXIT => {
            state.exits.push(body[0]);
            state.reading = None;
            if let Some(transfer) = state.transfer.take() {
                if transfer.received.contains(&false) {
                    return Err(NACK_INCOMPLETE);
                }
                if VEX_CRC32.checksum(&transfer.file.data) != transfer.file.crc {
                    return Err(NACK_PROGRAM_CRC);
                }
                state.files.insert(transfer.key, transfer.file);
            }
        }
        FILE_ERASE => {
            state.files.remove(&(body[0], text(&body[2..])));
        }
        FILE_DIR => {
            let count = names(state, body[0]).len() as u16;
            state.read_address = u32::from(body[0]);
            reply.extend(count.to_le_bytes());
        }
        FILE_DIR_ENTRY => {
            let vendor = state.read_address as u8;
            let name = names(state, vendor)
                .get(usize::from(body[0]))
                .cloned()
                .ok_or(NACK)?;
            let file = &state.files[&(vendor, name.clone())];
            reply.push(body[0]);
            describe(file, &mut reply);
            reply.extend(name.as_bytes());
            reply.push(0);
        }
        FILE_GET_INFO => match state.files.get(&(body[0], text(&body[2..]))) {
            None => reply.push(NACK),
            Some(file) => {
                let (vendor, link) = file.link.clone().unwrap_or_default();
                reply.push(vendor);
                describe(file, &mut reply);
                let mut name = link.into_bytes();
                name.resize(24, 0);
                reply.extend(name);
            }
        },
        SYS_KV_LOAD => {
            let value = state.values.get(&text(body)).cloned().unwrap_or_default();
            reply.extend(value.as_bytes());
            reply.push(0);
        }
        SYS_KV_SAVE => {
            let key = text(body);
            let value = text(&body[key.len() + 1..]);
            state.values.insert(key, value);
        }
        SYS_SCREEN_CAP => {}
        USER_READ => {
            reply.push(body[0]);
            if body[0] == READ_CHANNEL {
                let count = state.output.len().min(usize::from(body[1]));
                reply.extend(state.output.drain(..count));
            } else {
                assert_eq!(usize::from(body[1]), body.len() - 2);
                state.input.extend(&body[2..]);
            }
        }
        other => panic!("unexpected command {other:#04x}"),
    }
    Ok(reply)
}

fn begin(body: &[u8], state: &mut State, reply: &mut Vec<u8>) -> Result<(), u8> {
    let key = (body[2], text(&body[28..]));
    let (address, size) = (word(body, 8), word(body, 4) as usize);
    reply.extend(state.window.to_le_bytes());
    if body[0] == WRITE {
        state.transfer = Some(Transfer {
            key,
            file: File {
                data: vec![0; size],
                address,
                crc: word(body, 12),
                kind: body[16..20].to_vec(),
                timestamp: word(body, 20),
                link: None,
            },
            received: vec![false; size],
        });
        reply.extend((size as u32).to_le_bytes());
        reply.extend([0; 4]);
        return Ok(());
    }
    let data = if body[1] == CBUF {
        state.screen.clone()
    } else {
        state.files.get(&key).ok_or(NACK)?.data.clone()
    };
    reply.extend((data.len() as u32).to_le_bytes());
    reply.extend([0; 4]);
    state.read_address = address;
    state.reading = Some(data);
    Ok(())
}

fn names(state: &State, vendor: u8) -> Vec<String> {
    let owned = state.files.keys().filter(|key| key.0 == vendor);
    owned.map(|key| key.1.clone()).collect()
}

fn describe(file: &File, reply: &mut Vec<u8>) {
    reply.extend((file.data.len() as u32).to_le_bytes());
    reply.extend(file.address.to_le_bytes());
    reply.extend(file.crc.to_le_bytes());
    reply.extend(&file.kind);
    reply.extend(file.timestamp.to_le_bytes());
    reply.extend([0, 0, 0, 1]);
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + WORD].try_into().unwrap())
}

fn text(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    String::from_utf8(bytes[..end].to_vec()).unwrap()
}

fn frame(command: u8, payload: &[u8]) -> Vec<u8> {
    let mut packet = REPLY_HEADER.to_vec();
    packet.push(command);
    if payload.len() >= usize::from(WIDE) {
        packet.push((payload.len() >> 8) as u8 | WIDE);
    }
    packet.push(payload.len() as u8);
    packet.extend(payload);
    packet
}

fn checked_frame(payload: &[u8]) -> Vec<u8> {
    let mut padded = payload.to_vec();
    padded.extend([0; 2]);
    let mut packet = frame(USER_CDC, &padded);
    packet.truncate(packet.len() - 2);
    let crc = crc16(&packet);
    packet.extend(crc.to_be_bytes());
    packet
}

fn crc16(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0, |crc, byte| {
        (0..8).fold(crc ^ u16::from(*byte) << 8, |crc, _| {
            (crc << 1) ^ if crc & 0x8000 != 0 { 0x1021 } else { 0 }
        })
    })
}
