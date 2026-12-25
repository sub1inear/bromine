/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

const HOME: &str = "home";
const PATIENCE: Duration = Duration::from_secs(20);
static COUNT: AtomicUsize = AtomicUsize::new(0);

fn temporary() -> PathBuf {
    let directory = std::env::temp_dir();
    match cfg!(unix) {
        true => directory.canonicalize().unwrap(),
        false => directory,
    }
}

pub struct Sandbox(PathBuf);

impl Sandbox {
    pub fn new() -> Self {
        let id = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("bromine-cli-{}-{id}", std::process::id());
        let sandbox = Self(temporary().join(name));
        let state = json!({"depots": {}, "imported_pros_cli": true, "added_library_depots": true});
        sandbox.write("home/conductor.json", state.to_string());
        sandbox
    }

    pub fn path(&self, file: &str) -> PathBuf {
        self.0.join(file)
    }

    pub fn write(&self, file: &str, data: impl AsRef<[u8]>) {
        let path = self.path(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, data).unwrap();
    }

    pub fn read(&self, file: &str) -> Option<String> {
        fs::read_to_string(self.path(file)).ok()
    }

    pub fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_bromine"));
        command
            .args(args)
            .current_dir(&self.0)
            .env("BROMINE_HOME", self.path(HOME))
            .stdin(Stdio::null());
        command
    }

    pub fn run(&self, args: &[&str]) -> Run {
        Run::new(
            self.command(&[&["--json"], args].concat())
                .output()
                .unwrap(),
        )
    }

    pub fn session(&self, args: &[&str]) -> Session {
        Session::new(self.command(args))
    }

    pub fn ok(&self, args: &[&str]) -> Run {
        let run = self.run(args);
        assert!(run.success, "{args:?}: {run:?}");
        run
    }

    pub fn fails(&self, args: &[&str]) -> String {
        let run = self.run(args);
        assert!(!run.success, "{args:?}: {run:?}");
        assert!(!run.stderr.contains("panicked"), "{args:?}: {run:?}");
        run.text("error")
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

#[derive(Debug)]
pub struct Run {
    pub success: bool,
    pub records: Vec<Value>,
    pub stderr: String,
}

impl Run {
    pub fn new(output: Output) -> Self {
        let stdout = String::from_utf8(output.stdout).unwrap();
        Self {
            success: output.status.success(),
            records: stdout
                .lines()
                .map(|line| serde_json::from_str(line).expect(line))
                .collect(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }

    pub fn text(&self, level: &str) -> String {
        self.records
            .iter()
            .filter(|record| record["level"] == level)
            .filter_map(|record| record["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn result(&self, kind: &str) -> &Value {
        let found = self.records.iter().find(|record| record["kind"] == kind);
        &found.expect(kind)["data"]
    }
}

pub struct Session {
    child: Child,
    input: Option<ChildStdin>,
    lines: Receiver<String>,
}

impl Session {
    fn new(mut command: Command) -> Self {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let (sender, lines) = mpsc::channel();
        thread::spawn(move || {
            for line in stdout.lines().map_while(Result::ok) {
                if sender.send(line).is_err() {
                    return;
                }
            }
        });
        Self {
            input: child.stdin.take(),
            child,
            lines,
        }
    }

    pub fn send(&mut self, line: &str) {
        writeln!(self.input.as_mut().unwrap(), "{line}").unwrap();
    }

    pub fn line(&self) -> String {
        self.lines.recv_timeout(PATIENCE).expect("no more output")
    }

    pub fn until(&self, wanted: impl Fn(&Value) -> bool) -> Value {
        loop {
            let value = serde_json::from_str(&self.line()).unwrap();
            if wanted(&value) {
                return value;
            }
        }
    }

    pub fn finish(&mut self) -> bool {
        self.input = None;
        let started = Instant::now();
        while started.elapsed() < PATIENCE {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status.success();
            }
            thread::sleep(Duration::from_millis(5));
        }
        panic!("the program did not stop");
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

type Pages = Arc<Mutex<BTreeMap<String, Vec<u8>>>>;

pub struct Server {
    pages: Pages,
    address: String,
}

impl Server {
    pub fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let pages = Pages::default();
        thread::spawn({
            let pages = pages.clone();
            move || {
                for stream in listener.incoming() {
                    let mut stream = stream.unwrap();
                    let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                    let request = lines.next().unwrap().unwrap();
                    while lines
                        .next()
                        .is_some_and(|line| line.is_ok_and(|l| !l.is_empty()))
                    {}
                    let path = request.split(' ').nth(1).unwrap();
                    let page = pages.lock().unwrap().get(path).cloned();
                    let status = if page.is_some() {
                        "200 OK"
                    } else {
                        "404 Not Found"
                    };
                    let body = page.unwrap_or_default();
                    let length = body.len();
                    let head = format!(
                        "HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
                    );
                    stream.write_all(head.as_bytes()).ok();
                    stream.write_all(&body).ok();
                }
            }
        });
        Self { pages, address }
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", self.address)
    }

    pub fn set(&self, path: &str, body: impl Into<Vec<u8>>) {
        self.pages
            .lock()
            .unwrap()
            .insert(path.to_owned(), body.into());
    }

    pub fn clear(&self) {
        self.pages.lock().unwrap().clear();
    }
}
