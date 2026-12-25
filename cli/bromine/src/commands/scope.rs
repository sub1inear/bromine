/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::collections::BTreeMap;
use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use bromine_project::Project;
use bromine_scope::{ScopeHost, SourceKind, Stream};
use bromine_serial::stream::{FrameDecoder, Record, TextDecoder, UserPort};

use super::path::route_dialect;
use super::terminal::resolve_port;
use crate::cli::{ScopeCommand, ScopeServeArgs};
use crate::output::Output;

const POLL_INTERVAL: Duration = Duration::from_millis(500);
const IDLE_READ: Duration = Duration::from_millis(10);
const READ_BUFFER: usize = 4096;
const STDOUT_STREAM: &[u8] = b"sout";
const STDERR_STREAM: &[u8] = b"serr";
const KERNEL_STREAM: &[u8] = b"kdbg";

enum Event {
    Request(String),
    InputClosed,
    Output(Stream, String, Instant),
    Ended(String),
}

pub fn run(command: ScopeCommand, out: &Output) -> Result<()> {
    match command {
        ScopeCommand::Serve(args) => serve(args, out),
    }
}

fn serve(args: ScopeServeArgs, out: &Output) -> Result<()> {
    if !args.stdio {
        bail!("only --stdio is supported");
    }
    let project =
        Project::find(&args.project.project).and_then(|file| file.parent().map(Path::to_path_buf));
    let dialect = route_dialect(
        &args.dialect,
        project.as_deref().unwrap_or(&args.project.project),
    );
    let mut host = ScopeHost::new(project.as_deref(), dialect)?;
    let (events, received) = mpsc::channel();
    read_requests(events.clone());
    let mut child = None;
    if let Some(port) = &args.port {
        let (kind, name) = open_brain(port, events.clone(), out)?;
        host.set_source(kind, &name);
    } else if let Some(program) = &args.exec {
        let cwd = project
            .clone()
            .or_else(|| program.parent().map(Path::to_path_buf));
        child = Some(run_program(program, cwd.as_deref(), &events)?);
        let name = program.file_name().map_or_else(
            || program.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        host.set_source(SourceKind::Sim, &name);
    }
    drop(events);
    let result = relay(&mut host, &received);
    if let Some(mut child) = child {
        child.kill().ok();
        child.wait().ok();
    }
    result
}

fn relay(host: &mut ScopeHost, received: &mpsc::Receiver<Event>) -> Result<()> {
    let mut stdout = io::stdout().lock();
    write_lines(&mut stdout, host.start())?;
    let mut polled = Instant::now();
    loop {
        let wait = POLL_INTERVAL.saturating_sub(polled.elapsed());
        let lines = match received.recv_timeout(wait) {
            Ok(Event::Request(line)) => host.receive(&line),
            Ok(Event::Output(stream, text, at)) => host.output(stream, &text, at),
            Ok(Event::Ended(reason)) => host.end(&reason),
            Ok(Event::InputClosed) | Err(RecvTimeoutError::Disconnected) => return Ok(()),
            Err(RecvTimeoutError::Timeout) => Vec::new(),
        };
        write_lines(&mut stdout, lines)?;
        if polled.elapsed() >= POLL_INTERVAL {
            polled = Instant::now();
            write_lines(&mut stdout, host.poll())?;
        }
    }
}

fn write_lines(stdout: &mut impl Write, lines: Vec<String>) -> Result<()> {
    if lines.is_empty() {
        return Ok(());
    }
    for line in lines {
        writeln!(stdout, "{line}")?;
    }
    stdout.flush()?;
    Ok(())
}

fn read_requests(events: Sender<Event>) {
    thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            let Ok(line) = line else {
                break;
            };
            if !line.trim().is_empty() && events.send(Event::Request(line)).is_err() {
                return;
            }
        }
        events.send(Event::InputClosed).ok();
    });
}

fn open_brain(port: &str, events: Sender<Event>, out: &Output) -> Result<(SourceKind, String)> {
    let Some((name, controller)) = resolve_port(port, out)? else {
        bail!("no V5 user port was found");
    };
    let notify = out.clone();
    let mut user = match controller {
        true => UserPort::open_wireless(&name, |text| notify.info(text))?,
        false => UserPort::open_wired(&name)?,
    };
    let kind = if controller {
        SourceKind::Radio
    } else {
        SourceKind::Usb
    };
    thread::spawn(move || {
        let mut decoder = FrameDecoder::default();
        let mut texts: BTreeMap<Vec<u8>, TextDecoder> = BTreeMap::new();
        loop {
            let bytes = match user.read() {
                Ok(bytes) => bytes,
                Err(error) => {
                    events
                        .send(Event::Ended(format!(
                            "Connection to the V5 broken: {error:#}"
                        )))
                        .ok();
                    return;
                }
            };
            if bytes.is_empty() {
                thread::sleep(IDLE_READ);
                continue;
            }
            for record in decoder.push(&bytes) {
                let Record::Frame(frame) = record else {
                    continue;
                };
                let stream = match frame.stream.as_slice() {
                    STDOUT_STREAM => Stream::Stdout,
                    STDERR_STREAM => Stream::Stderr,
                    KERNEL_STREAM => Stream::Kernel,
                    _ => continue,
                };
                let text = texts.entry(frame.stream).or_default().push(&frame.payload);
                if events
                    .send(Event::Output(stream, text, Instant::now()))
                    .is_err()
                {
                    return;
                }
            }
        }
    });
    Ok((kind, name))
}

fn run_program(program: &Path, cwd: Option<&Path>, events: &Sender<Event>) -> Result<Child> {
    let mut command = Command::new(program);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(cwd) = cwd {
        command.current_dir(cwd);
    }
    let mut child = command
        .spawn()
        .with_context(|| format!("cannot run {}", program.display()))?;
    if let Some(stdout) = child.stdout.take() {
        forward(
            stdout,
            Stream::Stdout,
            events.clone(),
            Some(program.to_path_buf()),
        );
    }
    if let Some(stderr) = child.stderr.take() {
        forward(stderr, Stream::Stderr, events.clone(), None);
    }
    Ok(child)
}

fn forward(
    mut reader: impl Read + Send + 'static,
    stream: Stream,
    events: Sender<Event>,
    program: Option<PathBuf>,
) {
    thread::spawn(move || {
        let mut buffer = [0; READ_BUFFER];
        let mut decoder = TextDecoder::default();
        loop {
            match reader.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(read) => {
                    let text = decoder.push(&buffer[..read]);
                    if events
                        .send(Event::Output(stream, text, Instant::now()))
                        .is_err()
                    {
                        return;
                    }
                }
            }
        }
        events
            .send(Event::Output(stream, decoder.finish(), Instant::now()))
            .ok();
        if let Some(program) = program {
            events
                .send(Event::Ended(format!("{} exited", program.display())))
                .ok();
        }
    });
}
