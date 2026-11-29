/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::fmt::Write as _;
use std::io::{self, BufRead, IsTerminal, Write};

use bromine_project::Interaction;
use serde::Serialize;
use serde_json::json;

const PERCENT: u64 = 100;
const MEBIBYTE: u64 = 1 << 20;
const KIBIBYTE: u64 = 1 << 10;
const MACHINE_PREFIX: &str = "Uc&42BWAaQ";
const NOTIFY_VALUE: u64 = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Human,
    Json,
    Machine,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Debug,
    Info,
    Warning,
    Error,
}

impl Level {
    fn name(self) -> &'static str {
        match self {
            Self::Debug => "debug",
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }

    fn machine_name(self) -> &'static str {
        match self {
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warning => "WARNING",
            Self::Error => "ERROR",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Output {
    mode: Mode,
    threshold: Level,
    interactive: bool,
}

impl Output {
    pub fn new(mode: Mode, threshold: Level) -> Self {
        let interactive =
            mode == Mode::Human && io::stdin().is_terminal() && io::stderr().is_terminal();
        Self {
            mode,
            threshold,
            interactive,
        }
    }

    pub fn debug(&self, message: &str) {
        self.log(Level::Debug, message);
    }

    pub fn info(&self, message: &str) {
        self.log(Level::Info, message);
    }

    pub fn warn(&self, message: &str) {
        self.log(Level::Warning, message);
    }

    pub fn error(&self, message: &str) {
        self.log(Level::Error, message);
    }

    pub fn log(&self, level: Level, message: &str) {
        if level < self.threshold {
            return;
        }
        match (self.mode, level) {
            (Mode::Json, _) => {
                emit(&json!({ "type": "message", "level": level.name(), "text": message }));
                return;
            }
            (Mode::Machine, Level::Info) => {
                notify(
                    "echo",
                    json!({ "text": format!("{message}
") }),
                );
                return;
            }
            (Mode::Machine, _) => {
                let name = level.machine_name();
                machine(&json!({
                    "type": "log/message",
                    "level": name,
                    "message": format!("{name} - {message}"),
                    "simpleMessage": message,
                }));
                return;
            }
            (Mode::Human, _) => {}
        }
        match level {
            Level::Debug => eprintln!("{message}"),
            Level::Info => println!("{message}"),
            Level::Warning => eprintln!("Warning: {message}"),
            Level::Error => eprintln!("Error: {message}"),
        }
    }

    pub fn result<T: Serialize>(&self, kind: &str, data: &T, human: impl FnOnce() -> String) {
        match self.mode {
            Mode::Json => emit(&json!({ "type": "result", "kind": kind, "data": data })),
            Mode::Machine => machine(&json!({
                "type": "finalize",
                "method": kind,
                "data": data,
                "human": human().trim_end(),
            })),
            Mode::Human => {
                let text = human();
                if !text.is_empty() {
                    println!("{}", text.trim_end());
                }
            }
        }
    }

    pub fn json(&self) -> bool {
        self.mode == Mode::Json
    }

    pub fn captures_output(&self) -> bool {
        self.mode != Mode::Human
    }

    pub fn stream(&self, stream: &str, text: &str) {
        match self.mode {
            Mode::Machine => notify(
                "echo",
                json!({ "text": format!("{text}
") }),
            ),
            _ => emit(&json!({ "type": "output", "stream": stream, "text": text })),
        }
    }

    pub fn confirm(&self, question: &str, default: bool) -> bool {
        if !self.interactive {
            return default;
        }
        let choices = if default { "[Y/n]" } else { "[y/N]" };
        eprint!("{question} {choices} ");
        io::stderr().flush().ok();
        let mut answer = String::new();
        if io::stdin().lock().read_line(&mut answer).is_err() {
            return default;
        }
        match answer.trim().to_ascii_lowercase().as_str() {
            "y" | "yes" => true,
            "n" | "no" => false,
            _ => default,
        }
    }

    pub fn choose(&self, question: &str, choices: &[String]) -> Option<usize> {
        if !self.interactive || choices.is_empty() {
            return None;
        }
        loop {
            eprint!("{question} [{}]: ", choices.join(" | "));
            io::stderr().flush().ok();
            let mut answer = String::new();
            match io::stdin().lock().read_line(&mut answer) {
                Ok(0) | Err(_) => return None,
                Ok(_) => {}
            }
            let answer = answer.trim();
            if answer.is_empty() {
                return Some(0);
            }
            if let Some(index) = choices.iter().position(|choice| choice == answer) {
                return Some(index);
            }
        }
    }

    pub fn interaction(&self) -> Prompter<'_> {
        Prompter(self)
    }

    pub fn progress(&self, task: &str) -> Progress<'_> {
        let live =
            self.mode == Mode::Human && self.threshold <= Level::Info && io::stderr().is_terminal();
        Progress {
            out: self,
            task: task.to_owned(),
            live,
            step: None,
            drawn: false,
        }
    }
}

pub struct Progress<'a> {
    out: &'a Output,
    task: String,
    live: bool,
    step: Option<u64>,
    drawn: bool,
}

impl Progress<'_> {
    pub fn rename(&mut self, task: &str) {
        if self.task != task {
            self.task = task.to_owned();
            self.step = None;
        }
    }

    pub fn update(&mut self, done: u64, total: Option<u64>) {
        let step = match total {
            Some(total) if total > 0 => done.saturating_mul(PERCENT) / total,
            _ => done / MEBIBYTE,
        };
        if self.step == Some(step) {
            return;
        }
        self.step = Some(step);
        if self.out.mode == Mode::Json {
            emit(&json!({ "type": "progress", "task": self.task, "done": done, "total": total }));
        } else if self.out.mode == Mode::Machine {
            let mut data = json!({ "text": self.task });
            if let Some(total) = total.filter(|total| *total > 0) {
                data["pct"] = json!(done.min(total) as f64 / total as f64);
            }
            notify("progress", data);
        } else if self.live {
            let amount = match total {
                Some(total) if total > 0 && total < MEBIBYTE => {
                    format!("{step}% of {} KiB", total.div_ceil(KIBIBYTE))
                }
                Some(total) if total > 0 => format!("{step}% of {} MiB", total.div_ceil(MEBIBYTE)),
                _ => format!("{} MiB", done / MEBIBYTE),
            };
            eprint!("\r{}: {amount}", self.task);
            io::stderr().flush().ok();
            self.drawn = true;
        }
    }
}

impl Drop for Progress<'_> {
    fn drop(&mut self) {
        if self.drawn {
            eprintln!();
        }
    }
}

pub struct Prompter<'a>(&'a Output);

impl Interaction for Prompter<'_> {
    fn confirm(&mut self, question: &str, default: bool) -> bool {
        self.0.confirm(question, default)
    }

    fn warn(&mut self, message: &str) {
        self.0.warn(message);
    }
}

fn emit(value: &serde_json::Value) {
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{value}").ok();
}

fn machine(value: &serde_json::Value) {
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{MACHINE_PREFIX}{value}").ok();
}

fn notify(method: &str, mut data: serde_json::Value) {
    data["type"] = json!(format!("notify/{method}"));
    data["notify_value"] = json!(NOTIFY_VALUE);
    machine(&data);
}

pub fn table(headers: &[&str], rows: &[Vec<String>]) -> String {
    let mut widths: Vec<usize> = headers.iter().map(|h| h.len()).collect();
    for row in rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.len());
        }
    }
    let mut text = String::new();
    let mut line = |cells: &mut dyn Iterator<Item = &str>| {
        let row: Vec<String> = cells
            .zip(&widths)
            .map(|(cell, width)| format!("{cell:<width$}"))
            .collect();
        writeln!(text, "{}", row.join("  ").trim_end()).ok();
    };
    line(&mut headers.iter().copied());
    line(
        &mut widths
            .iter()
            .map(|width| "-".repeat(*width))
            .collect::<Vec<_>>()
            .iter()
            .map(String::as_str),
    );
    for row in rows {
        line(&mut row.iter().map(String::as_str));
    }
    text
}
