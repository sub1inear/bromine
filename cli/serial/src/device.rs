/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use tokio::runtime::{Builder, Runtime};
use vex_v5_serial::protocol::cdc::{
    ProductFlags, ProductType, SystemVersionPacket, SystemVersionReplyPacket,
    SystemVersionReplyPayload,
};
use vex_v5_serial::protocol::cdc2::Cdc2Ack;
use vex_v5_serial::protocol::cdc2::file::{
    DirectoryEntryPacket, DirectoryEntryPayload, DirectoryEntryReplyPacket,
    DirectoryFileCountPacket, DirectoryFileCountPayload, DirectoryFileCountReplyPacket,
    ExtensionType, FileControlGroup, FileControlPacket, FileControlReplyPacket, FileDataReadPacket,
    FileDataReadPayload, FileDataReadReplyPacket, FileDataWritePacket, FileDataWritePayload,
    FileDataWriteReplyPacket, FileErasePacket, FileErasePayload, FileEraseReplyPacket,
    FileExitAction, FileInitOption, FileLinkPacket, FileLinkPayload, FileLinkReplyPacket,
    FileLoadAction, FileLoadActionPacket, FileLoadActionPayload, FileLoadActionReplyPacket,
    FileMetadata, FileMetadataPayload, FileTransferExitPacket, FileTransferExitReplyPacket,
    FileTransferInitializePacket, FileTransferInitializePayload, FileTransferInitializeReplyPacket,
    FileTransferOperation, FileTransferTarget, FileVendor, RadioChannel,
};
use vex_v5_serial::protocol::cdc2::system::{
    KeyValueLoadPacket, KeyValueLoadReplyPacket, KeyValueSavePacket, KeyValueSavePayload,
    KeyValueSaveReplyPacket, ScreenCapturePacket, ScreenCapturePayload, ScreenCaptureReplyPacket,
    SystemStatus, SystemStatusPacket, SystemStatusReplyPacket,
};
use vex_v5_serial::protocol::{Decode, Encode, FixedString, VEX_CRC32, Version};
use vex_v5_serial::serial::{SerialConnection, SerialDevice, SerialError};
use vex_v5_serial::{CheckHeader, Connection};

use crate::packets::{
    FileInfo, FileInfoPacket, FileInfoReplyPacket, UserFifo, UserFifoPacket, UserFifoReplyPacket,
    file_name,
};

const WIRED_TIMEOUT: Duration = Duration::from_millis(500);
const WIRELESS_TIMEOUT: Duration = Duration::from_secs(2);
const OPEN_TIMEOUT: Duration = Duration::from_secs(1);
const RETRIES: usize = 3;
const MIN_EXIT_TIMEOUT: Duration = Duration::from_secs(5);
const EXIT_BYTES_PER_SECOND: f64 = 50_000.0;
const CHANNEL_SETTLE: Duration = Duration::from_millis(250);
const CHANNEL_POLL: Duration = Duration::from_millis(250);
const CHANNEL_TIMEOUT: Duration = Duration::from_secs(5);
const WORD: usize = 4;
const MAX_CHUNK: usize = 4096;
const ERASE_ALL: u8 = 0x80;
const FILE_VERSION: Version = Version {
    major: 0,
    minor: 0,
    build: 0,
    beta: 1,
};
const USER_CHANNEL_READ: u8 = 1;
const USER_CHANNEL_WRITE: u8 = 2;
const USER_READ_LENGTH: u8 = 0x40;
const USER_WRITE_CHUNK: usize = 224;
const KEY_LENGTH: usize = 31;
const VALUE_LENGTH: usize = 255;
pub const QSPI_ADDRESS: u32 = 0x0380_0000;
pub const SCREEN_WIDTH: usize = 512;
pub const SCREEN_HEIGHT: usize = 272;
pub const SCREEN_VISIBLE_WIDTH: usize = 480;
const PIXEL_BYTES: usize = 4;

pub use vex_v5_serial::protocol::cdc2::file::FileExitAction as AfterUpload;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vendor {
    User,
    System,
    Rms,
    Pros,
    Mw,
}

impl Vendor {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name.to_ascii_lowercase().as_str() {
            "user" => Self::User,
            "system" => Self::System,
            "rms" => Self::Rms,
            "pros" => Self::Pros,
            "mw" => Self::Mw,
            _ => return None,
        })
    }

    pub fn id(self) -> u8 {
        self.file_vendor() as u8
    }

    fn file_vendor(self) -> FileVendor {
        match self {
            Self::User => FileVendor::User,
            Self::System => FileVendor::Sys,
            Self::Rms => FileVendor::Dev1,
            Self::Pros => FileVendor::Dev2,
            Self::Mw => FileVendor::Dev3,
        }
    }

    fn from_id(id: u8) -> Option<Self> {
        [Self::User, Self::System, Self::Rms, Self::Pros, Self::Mw]
            .into_iter()
            .find(|vendor| vendor.id() == id)
    }
}

#[derive(Clone, Debug)]
pub struct DirectoryEntry {
    pub index: u8,
    pub name: String,
    pub size: u32,
    pub address: u32,
    pub crc: u32,
    pub kind: String,
    pub timestamp: Option<i32>,
}

pub struct WriteRequest<'a> {
    pub name: &'a str,
    pub vendor: Vendor,
    pub target: FileTransferTarget,
    pub kind: &'a str,
    pub address: u32,
    pub data: &'a [u8],
    pub link: Option<(&'a str, Vendor)>,
    pub after: FileExitAction,
    pub timestamp: i32,
}

#[derive(Clone, Copy)]
struct Span<'a> {
    name: &'a str,
    vendor: Vendor,
    target: FileTransferTarget,
    address: u32,
    start: u32,
    length: Option<u32>,
}

pub struct Device {
    runtime: Runtime,
    connection: SerialConnection,
    port: String,
    timeout: Duration,
    status: Option<SystemStatus>,
    switched_channel: bool,
}

impl Device {
    pub fn open(port: &str) -> Result<Self> {
        let runtime = Builder::new_current_thread()
            .enable_all()
            .build()
            .context("starting the serial runtime")?;
        let connection = {
            let _guard = runtime.enter();
            SerialDevice::Unknown {
                system_port: port.to_owned(),
            }
            .connect(OPEN_TIMEOUT)
            .map_err(|error| open_error(port, error))?
        };
        Ok(Self {
            runtime,
            connection,
            port: port.to_owned(),
            timeout: WIRED_TIMEOUT,
            status: None,
            switched_channel: false,
        })
    }

    pub fn port(&self) -> &str {
        &self.port
    }

    fn exchange<R: Decode + CheckHeader>(
        &mut self,
        packet: impl Encode + Clone,
        timeout: Duration,
    ) -> Result<R> {
        let connection = &mut self.connection;
        self.runtime
            .block_on(connection.handshake::<R>(timeout, RETRIES, packet))
            .map_err(|error| anyhow!("communicating with the V5 on {}: {error}", self.port))
    }

    fn exchange_once<R: Decode + CheckHeader>(
        &mut self,
        packet: impl Encode,
        timeout: Duration,
    ) -> Result<R> {
        let connection = &mut self.connection;
        self.runtime
            .block_on(async {
                connection.send(packet).await?;
                connection.recv::<R>(timeout).await
            })
            .map_err(|error| anyhow!("communicating with the V5 on {}: {error}", self.port))
    }

    pub fn system_version(&mut self) -> Result<SystemVersionReplyPayload> {
        let reply: SystemVersionReplyPacket =
            self.exchange(SystemVersionPacket::new(()), self.timeout)?;
        Ok(reply.payload)
    }

    pub fn system_status(&mut self) -> Result<SystemStatus> {
        if let Some(status) = self.status {
            return Ok(status);
        }
        let reply: SystemStatusReplyPacket =
            self.exchange(SystemStatusPacket::new(()), self.timeout)?;
        let status = acked(reply.payload)?;
        self.status = Some(status);
        Ok(status)
    }

    pub fn can_compress(&mut self) -> Result<bool> {
        const COMPRESSION: Version = Version {
            major: 1,
            minor: 0,
            build: 5,
            beta: 0,
        };
        let status = self.system_status()?;
        Ok(status
            .system_version
            .is_none_or(|version| version >= COMPRESSION))
    }

    pub fn is_wireless(&mut self) -> Result<bool> {
        let version = self.system_version()?;
        Ok(version.product_type == ProductType::Controller
            && version.flags.contains(ProductFlags::CONNECTED_WIRELESS))
    }

    pub fn enter_download_channel(&mut self, mut notify: impl FnMut(&str)) -> Result<()> {
        let version = self.system_version()?;
        if version.product_type != ProductType::Controller {
            return Ok(());
        }
        self.timeout = WIRELESS_TIMEOUT;
        if !version.flags.contains(ProductFlags::CONNECTED_WIRELESS) {
            bail!("V5 Controller doesn't appear to be connected to a V5 Brain");
        }
        notify("Transferring V5 to download channel");
        self.transfer_channel(RadioChannel::Download)?;
        self.switched_channel = true;
        thread::sleep(CHANNEL_SETTLE);
        let start = Instant::now();
        loop {
            let version = self.system_version()?;
            if version.flags.contains(ProductFlags::CONNECTED_WIRELESS) {
                return Ok(());
            }
            if start.elapsed() >= CHANNEL_TIMEOUT {
                bail!("Could not transfer V5 Controller to download channel");
            }
            thread::sleep(CHANNEL_POLL);
        }
    }

    pub fn leave_download_channel(&mut self) -> Result<bool> {
        if !self.switched_channel {
            return Ok(false);
        }
        self.switched_channel = false;
        self.transfer_channel(RadioChannel::Pit)?;
        Ok(true)
    }

    fn transfer_channel(&mut self, channel: RadioChannel) -> Result<()> {
        let reply: FileControlReplyPacket = self.exchange(
            FileControlPacket::new(FileControlGroup::Radio(channel)),
            self.timeout,
        )?;
        acked(reply.payload)
    }

    pub fn file_info(&mut self, name: &str, vendor: Vendor) -> Result<Option<FileInfo>> {
        let reply: FileInfoReplyPacket = self.exchange(
            FileInfoPacket::new(FileMetadataPayload {
                vendor: vendor.file_vendor(),
                reserved: 0,
                file_name: file_name(name),
            }),
            self.timeout,
        )?;
        Ok(reply.payload.ok().and_then(|info| info.0))
    }

    pub fn directory(&mut self, vendor: Vendor) -> Result<Vec<DirectoryEntry>> {
        let reply: DirectoryFileCountReplyPacket = self.exchange(
            DirectoryFileCountPacket::new(DirectoryFileCountPayload {
                vendor: vendor.file_vendor(),
                reserved: 0,
            }),
            self.timeout,
        )?;
        let count = acked(reply.payload)?;
        let mut entries = Vec::new();
        for index in 0..count {
            let index = u8::try_from(index).context("too many files on the V5")?;
            let reply: DirectoryEntryReplyPacket = self.exchange(
                DirectoryEntryPacket::new(DirectoryEntryPayload {
                    file_index: index,
                    reserved: 0,
                }),
                self.timeout,
            )?;
            let entry = acked(reply.payload)?;
            entries.push(DirectoryEntry {
                index: entry.file_index,
                name: entry.file_name.to_string(),
                size: entry.size,
                address: entry.load_address,
                crc: entry.crc,
                kind: entry
                    .metadata
                    .as_ref()
                    .map(|m| m.extension.to_string())
                    .unwrap_or_default(),
                timestamp: entry.metadata.as_ref().map(|m| m.timestamp),
            });
        }
        Ok(entries)
    }

    pub fn erase(&mut self, name: &str, vendor: Vendor, erase_all: bool) -> Result<()> {
        let reply: FileEraseReplyPacket = self.exchange(
            FileErasePacket::new(FileErasePayload {
                vendor: vendor.file_vendor(),
                reserved: if erase_all { ERASE_ALL } else { 0 },
                file_name: file_name(name),
            }),
            self.timeout,
        )?;
        acked(reply.payload)?;
        self.finish_transfer(FileExitAction::DoNothing, self.timeout)
    }

    pub fn load(&mut self, name: &str, vendor: Vendor, run: bool) -> Result<()> {
        let reply: FileLoadActionReplyPacket = self.exchange(
            FileLoadActionPacket::new(FileLoadActionPayload {
                vendor: vendor.file_vendor(),
                action: if run {
                    FileLoadAction::Run
                } else {
                    FileLoadAction::Stop
                },
                file_name: file_name(name),
            }),
            self.timeout,
        )?;
        acked(reply.payload)
    }

    pub fn write_file(
        &mut self,
        request: &WriteRequest,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<()> {
        let size = u32::try_from(request.data.len()).context("file too large for the V5")?;
        let reply: FileTransferInitializeReplyPacket = self.exchange(
            FileTransferInitializePacket::new(FileTransferInitializePayload {
                operation: FileTransferOperation::Write,
                target: request.target,
                vendor: request.vendor.file_vendor(),
                options: FileInitOption::Overwrite,
                file_size: size,
                load_address: request.address,
                write_file_crc: VEX_CRC32.checksum(request.data),
                metadata: metadata(request.kind, request.timestamp),
                file_name: file_name(request.name),
            }),
            self.timeout,
        )?;
        let window = acked(reply.payload)?.window_size;
        let outcome = self.write_contents(request, window, progress);
        if outcome.is_err() {
            self.finish_transfer(FileExitAction::DoNothing, self.timeout)
                .ok();
            self.erase(request.name, request.vendor, false).ok();
        }
        outcome
    }

    fn write_contents(
        &mut self,
        request: &WriteRequest,
        window: u16,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<()> {
        let total = request.data.len() as u64;
        if let Some((link, vendor)) = request.link {
            let reply: FileLinkReplyPacket = self.exchange(
                FileLinkPacket::new(FileLinkPayload {
                    vendor: vendor.file_vendor(),
                    reserved: 0,
                    required_file: file_name(link),
                }),
                self.timeout,
            )?;
            acked(reply.payload)?;
        }
        let chunk = chunk_size(window);
        let mut offset = 0usize;
        progress(0, total);
        for piece in request.data.chunks(chunk) {
            let mut bytes = piece.to_vec();
            bytes.resize(piece.len().next_multiple_of(WORD), 0);
            let address = request.address + offset as u32;
            let reply: FileDataWriteReplyPacket = self.exchange(
                FileDataWritePacket::new(FileDataWritePayload {
                    address: address as i32,
                    chunk_data: bytes,
                }),
                self.timeout,
            )?;
            acked(reply.payload)?;
            offset += piece.len();
            progress(offset as u64, total);
        }
        let exit_timeout =
            Duration::from_secs_f64(total as f64 / EXIT_BYTES_PER_SECOND).max(MIN_EXIT_TIMEOUT);
        self.finish_transfer(request.after, exit_timeout)
    }

    pub fn read_file(
        &mut self,
        name: &str,
        vendor: Vendor,
        target: FileTransferTarget,
        address: Option<u32>,
        length: Option<u32>,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<Vec<u8>> {
        let address = match address {
            Some(address) => address,
            None => {
                self.file_info(name, vendor)?
                    .ok_or_else(|| anyhow!("{name} does not exist on the V5"))?
                    .address
            }
        };
        let span = Span {
            name,
            vendor,
            target,
            address,
            start: 0,
            length,
        };
        self.read_span(&span, progress)
    }

    pub fn read_tail(
        &mut self,
        name: &str,
        vendor: Vendor,
        address: u32,
        size: u32,
        length: u32,
    ) -> Result<(u32, Vec<u8>)> {
        let start = size.saturating_sub(length) / WORD as u32 * WORD as u32;
        let span = Span {
            name,
            vendor,
            target: FileTransferTarget::Qspi,
            address,
            start,
            length: Some(size - start),
        };
        let data = self.read_span(&span, &mut |_, _| {})?;
        Ok((start, data))
    }

    fn read_span(&mut self, span: &Span, progress: &mut dyn FnMut(u64, u64)) -> Result<Vec<u8>> {
        let Span {
            name,
            vendor,
            target,
            address,
            start,
            length,
        } = *span;
        let reply: FileTransferInitializeReplyPacket = self.exchange(
            FileTransferInitializePacket::new(FileTransferInitializePayload {
                operation: FileTransferOperation::Read,
                target,
                vendor: vendor.file_vendor(),
                options: FileInitOption::None,
                file_size: 0,
                load_address: address,
                write_file_crc: 0,
                metadata: metadata("bin", 0),
                file_name: file_name(name),
            }),
            self.timeout,
        )?;
        let init = acked(reply.payload)?;
        let total = length.unwrap_or(init.file_size.saturating_sub(start)) as usize;
        let chunk = chunk_size(init.window_size);
        let mut data = Vec::with_capacity(total);
        progress(0, total as u64);
        while data.len() < total {
            let wanted = (total - data.len()).min(chunk);
            let reply: FileDataReadReplyPacket = self.exchange(
                FileDataReadPacket::new(FileDataReadPayload {
                    address: address + start + data.len() as u32,
                    size: wanted.next_multiple_of(WORD) as u16,
                }),
                self.timeout,
            )?;
            let (_, bytes) = reply
                .payload
                .unwrap()
                .map_err(|ack| anyhow!("the V5 refused the request: {ack}"))?;
            if bytes.is_empty() {
                bail!("the V5 returned no data for {name}");
            }
            data.extend_from_slice(&bytes[..wanted.min(bytes.len())]);
            progress(data.len() as u64, total as u64);
        }
        self.finish_transfer(FileExitAction::DoNothing, self.timeout)?;
        Ok(data)
    }

    fn finish_transfer(&mut self, after: FileExitAction, timeout: Duration) -> Result<()> {
        let reply: FileTransferExitReplyPacket =
            self.exchange_once(FileTransferExitPacket::new(after), timeout)?;
        acked(reply.payload)
    }

    pub fn capture_screen(&mut self, progress: &mut dyn FnMut(u64, u64)) -> Result<Vec<u8>> {
        let reply: ScreenCaptureReplyPacket = self.exchange(
            ScreenCapturePacket::new(ScreenCapturePayload { layer: None }),
            self.timeout,
        )?;
        acked(reply.payload)?;
        let length = (SCREEN_WIDTH * SCREEN_HEIGHT * PIXEL_BYTES) as u32;
        let raw = self.read_file(
            "",
            Vendor::System,
            FileTransferTarget::Cbuf,
            Some(0),
            Some(length),
            progress,
        )?;
        let mut rgb = Vec::with_capacity(SCREEN_VISIBLE_WIDTH * SCREEN_HEIGHT * 3);
        for row in raw.as_chunks::<{ SCREEN_WIDTH * PIXEL_BYTES }>().0 {
            for pixel in row
                .as_chunks::<PIXEL_BYTES>()
                .0
                .iter()
                .take(SCREEN_VISIBLE_WIDTH)
            {
                let value = u32::from_le_bytes(*pixel);
                rgb.extend_from_slice(&value.to_be_bytes()[1..]);
            }
        }
        Ok(rgb)
    }

    pub fn kv_read(&mut self, key: &str) -> Result<String> {
        let reply: KeyValueLoadReplyPacket = self.exchange(
            KeyValueLoadPacket::new(fixed::<KEY_LENGTH>(key)?),
            self.timeout,
        )?;
        Ok(acked(reply.payload)?.to_string())
    }

    pub fn kv_write(&mut self, key: &str, value: &str) -> Result<()> {
        let reply: KeyValueSaveReplyPacket = self.exchange(
            KeyValueSavePacket::new(KeyValueSavePayload {
                key: fixed::<KEY_LENGTH>(key)?,
                value: fixed::<VALUE_LENGTH>(value)?,
            }),
            self.timeout,
        )?;
        acked(reply.payload)
    }

    pub fn user_read(&mut self) -> Result<Vec<u8>> {
        let reply: UserFifoReplyPacket = self.exchange(
            UserFifoPacket::new(UserFifo {
                channel: USER_CHANNEL_READ,
                read_length: USER_READ_LENGTH,
                write: Vec::new(),
            }),
            self.timeout,
        )?;
        Ok(acked(reply.payload)?.data)
    }

    pub fn user_write(&mut self, data: &[u8]) -> Result<()> {
        for piece in data.chunks(USER_WRITE_CHUNK) {
            let reply: UserFifoReplyPacket = self.exchange(
                UserFifoPacket::new(UserFifo {
                    channel: USER_CHANNEL_WRITE,
                    read_length: piece.len() as u8,
                    write: piece.to_vec(),
                }),
                self.timeout,
            )?;
            acked(reply.payload)?;
        }
        Ok(())
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        self.leave_download_channel().ok();
    }
}

pub fn vendor_name(id: u8) -> String {
    match Vendor::from_id(id) {
        Some(Vendor::User) => "user".to_owned(),
        Some(Vendor::System) => "system".to_owned(),
        Some(Vendor::Rms) => "rms".to_owned(),
        Some(Vendor::Pros) => "pros".to_owned(),
        Some(Vendor::Mw) => "mw".to_owned(),
        None => id.to_string(),
    }
}

pub fn version_string(version: &Version) -> String {
    format!(
        "{}.{}.{}-{}",
        version.major, version.minor, version.build, version.beta
    )
}

pub fn vendor_from_id(id: u8) -> Option<Vendor> {
    Vendor::from_id(id)
}

fn chunk_size(window: u16) -> usize {
    match usize::from(window) {
        0 => MAX_CHUNK,
        window => (window.min(MAX_CHUNK) / WORD) * WORD,
    }
}

fn metadata(kind: &str, timestamp: i32) -> FileMetadata {
    FileMetadata {
        extension: file_name(kind),
        extension_type: ExtensionType::Binary,
        timestamp,
        version: FILE_VERSION,
    }
}

fn fixed<const N: usize>(text: &str) -> Result<FixedString<N>> {
    FixedString::new(text).map_err(|_| anyhow!("{text:?} is longer than {N} bytes"))
}

fn acked<T>(payload: Result<T, Cdc2Ack>) -> Result<T> {
    payload.map_err(|ack| anyhow!("the V5 refused the request: {ack}"))
}

fn open_error(port: &str, error: SerialError) -> anyhow::Error {
    match error {
        SerialError::SerialportError(inner) => anyhow!("opening {port}: {inner}"),
        other => anyhow!("opening {port}: {other}"),
    }
}
