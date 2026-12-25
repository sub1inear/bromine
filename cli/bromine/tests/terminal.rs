/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

#![cfg(target_os = "linux")]

mod support;

use std::io::{ErrorKind, Read, Write};
use std::time::{Duration, Instant};

use serde_json::Value;
use serialport::{SerialPort, TTYPort};
use support::Sandbox;

const PATIENCE: Duration = Duration::from_secs(20);
const POLL: Duration = Duration::from_millis(5);

struct Robot {
    host: TTYPort,
    device: TTYPort,
}

impl Robot {
    fn new() -> Self {
        let (mut host, device) = TTYPort::pair().unwrap();
        host.set_timeout(POLL).unwrap();
        Self { host, device }
    }

    fn port(&self) -> String {
        self.device.name().unwrap()
    }

    fn expect(&mut self, expected: &[u8]) {
        let started = Instant::now();
        let mut found = Vec::new();
        let mut buffer = [0; 256];
        while found.len() < expected.len() && started.elapsed() < PATIENCE {
            match self.host.read(&mut buffer) {
                Ok(count) => found.extend_from_slice(&buffer[..count]),
                Err(error) => assert_eq!(error.kind(), ErrorKind::TimedOut),
            }
        }
        assert_eq!(found, expected);
    }

    fn print(&mut self, stream: &[u8; 4], payload: &[u8]) {
        let frame = cobs(&[&stream[..], payload].concat());
        self.host.write_all(&frame).unwrap();
    }
}

fn cobs(data: &[u8]) -> Vec<u8> {
    let mut encoded = Vec::new();
    for block in data.split(|byte| *byte == 0) {
        let mut chunks = block.chunks(254).peekable();
        if chunks.peek().is_none() {
            encoded.push(1);
        }
        while let Some(chunk) = chunks.next() {
            encoded.push(chunk.len() as u8 + 1);
            encoded.extend_from_slice(chunk);
            if chunk.len() == 254 && chunks.peek().is_none() {
                encoded.push(1);
            }
        }
    }
    encoded.push(0);
    encoded
}

fn output(message: &Value) -> bool {
    message["type"] != "message"
}

#[test]
fn both_directions_reach_the_robot() {
    let sandbox = Sandbox::new();
    let mut robot = Robot::new();
    let args = ["--json", "terminal", &robot.port(), "--output", "log.txt"];
    let mut session = sandbox.session(&args);
    robot.expect(b"pRb");
    session.until(|m| m["text"] == "Established terminal connection");
    let long = "x".repeat(600);
    for (stream, text) in [(b"sout", "hello\n"), (b"serr", "bad\n"), (b"sout", &long)] {
        robot.print(stream, text.as_bytes());
        let message = session.until(output);
        assert_eq!(message["stream"], std::str::from_utf8(stream).unwrap());
        assert_eq!(message["text"], text);
    }
    session.send("go left");
    robot.expect(b"go left\n");
    robot.host.write_all(&[9, 1, 0]).unwrap();
    let warning = session.until(|m| m["level"] == "warning");
    assert_eq!(warning["text"], "Could not decode bytes: 0901");
    assert!(session.finish());
    assert_eq!(
        sandbox.read("log.txt").unwrap(),
        format!("hello\nbad\n{long}")
    );
}

#[test]
fn raw_and_hex_output_skip_decoding() {
    for (flag, expected) in [("--raw", "ab\n"), ("--hex", "61 62 0A ")] {
        let sandbox = Sandbox::new();
        let mut robot = Robot::new();
        let args = ["--json", "terminal", &robot.port(), "--no-banner", flag];
        let mut session = sandbox.session(&args);
        session.until(|m| m["text"] == "Established terminal connection");
        robot.host.write_all(b"ab\n").unwrap();
        let message = session.until(output);
        assert_eq!(message["stream"], "raw");
        assert_eq!(message["text"], expected);
        assert!(session.finish());
    }
}

#[test]
fn a_character_split_between_frames_stays_whole() {
    let sandbox = Sandbox::new();
    let mut robot = Robot::new();
    let session = sandbox.session(&["terminal", &robot.port(), "--no-banner"]);
    assert_eq!(session.line(), "Established terminal connection");
    robot.print(b"sout", b"caf\xc3");
    robot.print(b"sout", b"\xa9\n");
    assert_eq!(session.line(), "caf\u{e9}");
}
