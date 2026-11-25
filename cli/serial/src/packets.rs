/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use vex_v5_serial::protocol::cdc::cmds::USER_CDC;
use vex_v5_serial::protocol::cdc2::ecmds::{FILE_GET_INFO, USER_READ};
use vex_v5_serial::protocol::cdc2::file::FileMetadataPayload;
use vex_v5_serial::protocol::cdc2::{Cdc2CommandPacket, Cdc2ReplyPacket};
use vex_v5_serial::protocol::{Decode, DecodeError, Encode, FixedString};

const NO_FILE: u8 = 0xff;
const NAME_FIELD: usize = 24;
const EXTENSION_FIELD: usize = 4;

pub type FileInfoPacket = Cdc2CommandPacket<USER_CDC, FILE_GET_INFO, FileMetadataPayload>;
pub type FileInfoReplyPacket = Cdc2ReplyPacket<USER_CDC, FILE_GET_INFO, FileInfoReply>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileInfo {
    pub linked_vendor: u8,
    pub size: u32,
    pub address: u32,
    pub crc: u32,
    pub kind: String,
    pub timestamp: u32,
    pub version: u32,
    pub linked_name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileInfoReply(pub Option<FileInfo>);

impl Decode for FileInfoReply {
    fn decode(data: &mut &[u8]) -> Result<Self, DecodeError> {
        let linked_vendor = u8::decode(data)?;
        if linked_vendor == NO_FILE {
            return Ok(Self(None));
        }
        let size = u32::decode(data)?;
        let address = u32::decode(data)?;
        let crc = u32::decode(data)?;
        let kind = c_string(&<[u8; EXTENSION_FIELD]>::decode(data)?);
        let timestamp = u32::decode(data)?;
        let version = u32::decode(data)?;
        let linked_name = c_string(&<[u8; NAME_FIELD]>::decode(data)?);
        Ok(Self(Some(FileInfo {
            linked_vendor,
            size,
            address,
            crc,
            kind,
            timestamp,
            version,
            linked_name,
        })))
    }
}

pub type UserFifoPacket = Cdc2CommandPacket<USER_CDC, USER_READ, UserFifo>;
pub type UserFifoReplyPacket = Cdc2ReplyPacket<USER_CDC, USER_READ, UserFifoReply>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserFifo {
    pub channel: u8,
    pub read_length: u8,
    pub write: Vec<u8>,
}

impl Encode for UserFifo {
    fn size(&self) -> usize {
        2 + self.write.len()
    }

    fn encode(&self, data: &mut [u8]) {
        data[0] = self.channel;
        data[1] = self.read_length;
        data[2..2 + self.write.len()].copy_from_slice(&self.write);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserFifoReply {
    pub data: Vec<u8>,
}

impl Decode for UserFifoReply {
    fn decode(data: &mut &[u8]) -> Result<Self, DecodeError> {
        let _channel = u8::decode(data)?;
        let bytes = data.to_vec();
        *data = &[];
        Ok(Self { data: bytes })
    }
}

pub fn file_name<const N: usize>(name: &str) -> FixedString<N> {
    let mut end = name.len().min(N);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    FixedString::new(&name[..end]).unwrap_or_default()
}

pub fn c_string(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}
