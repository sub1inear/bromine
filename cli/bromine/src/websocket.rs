/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::io::ErrorKind;
use std::net::TcpStream;
use std::time::{Duration, Instant};

use anyhow::Result;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use sha1::{Digest, Sha1};
use tungstenite::protocol::{Role, WebSocketConfig};
use tungstenite::{Error, Message, WebSocket};

pub const VERSION: &str = "13";
const ACCEPT_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
const POLL_INTERVAL: Duration = Duration::from_millis(500);
const MAX_MESSAGE_BYTES: usize = 1024 * 1024;

pub trait Relay {
    fn start(&mut self) -> Vec<String>;
    fn receive(&mut self, text: &str) -> Vec<String>;
    fn poll(&mut self) -> Vec<String>;
}

pub fn accept_key(key: &str) -> String {
    let mut hasher = Sha1::new();
    hasher.update(key.as_bytes());
    hasher.update(ACCEPT_GUID.as_bytes());
    STANDARD.encode(hasher.finalize())
}

fn send(socket: &mut WebSocket<TcpStream>, messages: Vec<String>) -> Result<()> {
    for message in messages {
        socket.write(Message::text(message))?;
    }
    socket.flush()?;
    Ok(())
}

pub fn run(stream: TcpStream, relay: &mut impl Relay) -> Result<()> {
    stream.set_read_timeout(Some(POLL_INTERVAL))?;
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_MESSAGE_BYTES))
        .max_frame_size(Some(MAX_MESSAGE_BYTES));
    let mut socket = WebSocket::from_raw_socket(stream, Role::Server, Some(config));
    send(&mut socket, relay.start())?;
    let mut polled = Instant::now();
    loop {
        match socket.read() {
            Ok(Message::Text(text)) => {
                let replies = relay.receive(text.as_str());
                send(&mut socket, replies)?;
            }
            Ok(_) => {}
            Err(Error::Io(error))
                if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(Error::ConnectionClosed | Error::AlreadyClosed) => return Ok(()),
            Err(error) => return Err(error.into()),
        }
        if polled.elapsed() >= POLL_INTERVAL {
            polled = Instant::now();
            let updates = relay.poll();
            send(&mut socket, updates)?;
        }
    }
}
