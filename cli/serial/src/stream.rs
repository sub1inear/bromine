/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::io::{self, Read, Write};
use std::time::Duration;

use anyhow::{Context, Result};
use serialport::SerialPort;

use crate::device::Device;

const BAUD_RATE: u32 = 115_200;
const READ_TIMEOUT: Duration = Duration::from_millis(100);
const READ_BUFFER: usize = 4096;
const STREAM_ID: usize = 4;
const DELIMITER: u8 = 0;
const COBS_MAX_CODE: usize = 0xff;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub stream: Vec<u8>,
    pub payload: Vec<u8>,
}

#[derive(Debug)]
pub enum Record {
    Frame(Frame),
    Invalid(Vec<u8>),
}

#[derive(Debug, Default)]
pub struct FrameDecoder {
    buffer: Vec<u8>,
}

impl FrameDecoder {
    pub fn push(&mut self, bytes: &[u8]) -> Vec<Record> {
        self.buffer.extend_from_slice(bytes);
        let mut records = Vec::new();
        while let Some(end) = self.buffer.iter().position(|&b| b == DELIMITER) {
            let encoded: Vec<u8> = self.buffer.drain(..=end).take(end).collect();
            if encoded.is_empty() {
                continue;
            }
            match cobs_decode(&encoded) {
                Some(decoded) if decoded.len() >= STREAM_ID => {
                    let payload = decoded[STREAM_ID..].to_vec();
                    let mut stream = decoded;
                    stream.truncate(STREAM_ID);
                    records.push(Record::Frame(Frame { stream, payload }));
                }
                _ => records.push(Record::Invalid(encoded)),
            }
        }
        records
    }
}

#[derive(Debug, Default)]
pub struct TextDecoder {
    pending: Vec<u8>,
}

impl TextDecoder {
    pub fn push(&mut self, bytes: &[u8]) -> String {
        self.pending.extend_from_slice(bytes);
        let unfinished = self
            .pending
            .utf8_chunks()
            .last()
            .map(|chunk| chunk.invalid())
            .filter(|end| str::from_utf8(end).is_err_and(|error| error.error_len().is_none()))
            .map_or(0, <[u8]>::len);
        let complete = self.pending.len() - unfinished;
        let text = String::from_utf8_lossy(&self.pending[..complete]).into_owned();
        self.pending.drain(..complete);
        text
    }

    pub fn finish(&mut self) -> String {
        String::from_utf8_lossy(&std::mem::take(&mut self.pending)).into_owned()
    }
}

pub fn cobs_decode(encoded: &[u8]) -> Option<Vec<u8>> {
    let mut decoded = Vec::with_capacity(encoded.len());
    let mut index = 0;
    while index < encoded.len() {
        let code = encoded[index] as usize;
        let end = index + code;
        if code == 0 || end > encoded.len() {
            return None;
        }
        decoded.extend_from_slice(&encoded[index + 1..end]);
        index = end;
        if code < COBS_MAX_CODE && index < encoded.len() {
            decoded.push(0);
        }
    }
    Some(decoded)
}

pub enum UserPort {
    Wired(Box<dyn SerialPort>),
    Wireless(Box<Device>),
}

impl UserPort {
    pub fn open_wired(port: &str) -> Result<Self> {
        let port = serialport::new(port, BAUD_RATE)
            .timeout(READ_TIMEOUT)
            .open()
            .with_context(|| format!("opening {port}"))?;
        Ok(Self::Wired(port))
    }

    pub fn open_wireless(port: &str, notify: impl FnMut(&str)) -> Result<Self> {
        let mut device = Device::open(port)?;
        device.enter_download_channel(notify)?;
        Ok(Self::Wireless(Box::new(device)))
    }

    pub fn try_clone_writer(&self) -> Option<Box<dyn SerialPort>> {
        match self {
            Self::Wired(port) => port.try_clone().ok(),
            Self::Wireless(_) => None,
        }
    }

    pub fn read(&mut self) -> Result<Vec<u8>> {
        match self {
            Self::Wired(port) => {
                let mut buffer = vec![0; READ_BUFFER];
                match port.read(&mut buffer) {
                    Ok(count) => {
                        buffer.truncate(count);
                        Ok(buffer)
                    }
                    Err(error) if error.kind() == io::ErrorKind::TimedOut => Ok(Vec::new()),
                    Err(error) => Err(error).context("reading from the V5"),
                }
            }
            Self::Wireless(device) => device.user_read(),
        }
    }

    pub fn write(&mut self, data: &[u8]) -> Result<()> {
        match self {
            Self::Wired(port) => port.write_all(data).context("writing to the V5"),
            Self::Wireless(device) => device.user_write(data),
        }
    }
}
