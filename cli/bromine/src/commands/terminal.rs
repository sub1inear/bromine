/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use bromine_project::Project;
use bromine_serial::ports::PortKind;
use bromine_serial::stream::{Frame, FrameDecoder, Record, TextDecoder, UserPort};

use crate::cli::TerminalArgs;
use crate::output::Output;

use super::serial::resolve_v5_port;

const DEFAULT_PORT: &str = "default";
const V5_PORT: &str = "v5";
const CORTEX_PORT: &str = "cortex";
const SHARE_BACKEND: &str = "share";
const BANNER_REQUEST: &[u8] = b"pRb";
const STDOUT_STREAM: &[u8] = b"sout";
const STDERR_STREAM: &[u8] = b"serr";
const KERNEL_STREAM: &[u8] = b"kdbg";
const RAW_STREAM: &str = "raw";
const RED: &str = "\x1b[31m";
const KERNEL_STYLE: &str = "\x1b[42m\x1b[1m";
const RESET: &str = "\x1b[0m";
const IDLE_POLL: Duration = Duration::from_millis(10);

pub fn terminal(args: TerminalArgs, out: &Output) -> Result<()> {
    if args.backend == SHARE_BACKEND {
        bail!("Share backend is not yet implemented");
    }
    let Some((port, controller)) = resolve_port(&args.port, out)? else {
        bail!("no V5 user port was found");
    };
    let mut user = match controller {
        true => UserPort::open_wireless(&port, |text| out.info(text))?,
        false => UserPort::open_wired(&port)?,
    };
    run(&mut user, &args, out)
}

pub fn after_upload(out: &Output) -> Result<()> {
    let args = TerminalArgs {
        port: V5_PORT.to_owned(),
        backend: String::new(),
        raw: false,
        hex: false,
        ports: None,
        banner: false,
        no_banner: true,
        output: None,
    };
    terminal(args, out)
}

pub(super) fn resolve_port(port: &str, out: &Output) -> Result<Option<(String, bool)>> {
    let port = match port {
        DEFAULT_PORT => match Project::find(Path::new(".")) {
            Some(file) => Project::load(&file)?.target().to_owned(),
            None => {
                return match resolve_v5_port(None, PortKind::User, true, out)? {
                    Some(found) => Ok(Some((found.name, found.controller))),
                    None => bail!(
                        "You must be in a PROS project directory to enable default port selecting"
                    ),
                };
            }
        },
        other => other.to_owned(),
    };
    match port.as_str() {
        V5_PORT => {
            Ok(resolve_v5_port(None, PortKind::User, false, out)?.map(|p| (p.name, p.controller)))
        }
        CORTEX_PORT => bail!("Bromine only supports the V5; cortex devices need pros-cli"),
        name => Ok(resolve_v5_port(Some(name), PortKind::User, false, out)?
            .map(|p| (p.name, p.controller))),
    }
}

fn run(user: &mut UserPort, args: &TerminalArgs, out: &Output) -> Result<()> {
    let stop = Arc::new(AtomicBool::new(false));
    {
        let stop = Arc::clone(&stop);
        ctrlc::set_handler(move || stop.store(true, Ordering::SeqCst))
            .context("installing the Ctrl-C handler")?;
    }
    let input = spawn_input();
    let mut sink = Sink::new(args, out)?;

    if !args.no_banner {
        user.write(BANNER_REQUEST)?;
    }
    out.info("Established terminal connection");

    let mut decoder = FrameDecoder::default();
    let mut input_open = true;
    while !stop.load(Ordering::SeqCst) {
        while input_open {
            match input.try_recv() {
                Ok(line) => user.write(&line)?,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => input_open = false,
            }
        }
        if !input_open && out.json() {
            break;
        }
        let bytes = match user.read() {
            Ok(bytes) => bytes,
            Err(error) => {
                out.warn(&format!("Connection to the V5 broken: {error:#}"));
                break;
            }
        };
        if bytes.is_empty() {
            thread::sleep(IDLE_POLL);
            continue;
        }
        if args.raw || args.hex {
            sink.raw(&bytes)?;
            continue;
        }
        for record in decoder.push(&bytes) {
            match record {
                Record::Frame(frame) => sink.frame(&frame)?,
                Record::Invalid(bytes) => {
                    out.warn(&format!("Could not decode bytes: {}", hex(&bytes, "")));
                }
            }
        }
    }
    Ok(())
}

fn spawn_input() -> Receiver<Vec<u8>> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let stdin = io::stdin();
        let mut line = String::new();
        loop {
            line.clear();
            match stdin.lock().read_line(&mut line) {
                Ok(0) | Err(_) => return,
                Ok(_) => {
                    let text = line.replace("\r\n", "\n");
                    if sender.send(text.into_bytes()).is_err() {
                        return;
                    }
                }
            }
        }
    });
    receiver
}

struct Sink<'a> {
    out: &'a Output,
    hex: bool,
    log: Option<File>,
    decoders: BTreeMap<Vec<u8>, TextDecoder>,
}

impl<'a> Sink<'a> {
    fn new(args: &TerminalArgs, out: &'a Output) -> Result<Self> {
        let log = match &args.output {
            Some(path) => {
                out.info(&format!(
                    "Redirecting Terminal Output to File: {}",
                    path.display()
                ));
                Some(
                    OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(path)
                        .with_context(|| format!("opening {}", path.display()))?,
                )
            }
            None => None,
        };
        Ok(Self {
            out,
            hex: args.hex,
            log,
            decoders: BTreeMap::new(),
        })
    }

    fn decode(&mut self, stream: &[u8], bytes: &[u8]) -> String {
        self.decoders
            .entry(stream.to_vec())
            .or_default()
            .push(bytes)
    }

    fn raw(&mut self, bytes: &[u8]) -> Result<()> {
        let text = match self.hex {
            true => hex(bytes, " ") + " ",
            false => self.decode(RAW_STREAM.as_bytes(), bytes),
        };
        if text.is_empty() {
            return Ok(());
        }
        if self.out.json() {
            self.out.stream(RAW_STREAM, &text);
            return self.log(&text);
        }
        self.write(&text)
    }

    fn frame(&mut self, frame: &Frame) -> Result<()> {
        let payload = self.decode(&frame.stream, until_nul(&frame.payload));
        if payload.is_empty() {
            return Ok(());
        }
        if self.out.json() {
            self.out.stream(&text(&frame.stream), &payload);
            return self.log(&payload);
        }
        let shown = match frame.stream.as_slice() {
            STDOUT_STREAM => payload,
            STDERR_STREAM => format!("{RED}{payload}{RESET}"),
            KERNEL_STREAM => format!("{KERNEL_STYLE}\n\nKERNEL DEBUG:\t{payload}{RESET}\n"),
            stream => format!("{}{payload}", text(stream)),
        };
        self.write(&shown)
    }

    fn write(&mut self, text: &str) -> Result<()> {
        let mut stdout = io::stdout().lock();
        stdout.write_all(text.as_bytes()).ok();
        stdout.flush().ok();
        self.log(text)
    }

    fn log(&mut self, text: &str) -> Result<()> {
        if let Some(log) = &mut self.log {
            log.write_all(text.as_bytes())
                .context("writing the terminal output file")?;
        }
        Ok(())
    }
}

fn until_nul(bytes: &[u8]) -> &[u8] {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    &bytes[..end]
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(until_nul(bytes)).into_owned()
}

fn hex(bytes: &[u8], separator: &str) -> String {
    let mut text = String::new();
    for (index, byte) in bytes.iter().enumerate() {
        if index > 0 {
            text.push_str(separator);
        }
        write!(text, "{byte:02X}").ok();
    }
    text
}
