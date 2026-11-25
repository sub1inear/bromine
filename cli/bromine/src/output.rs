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
}

#[derive(Debug)]
pub struct Output {
    json: bool,
    threshold: Level,
    interactive: bool,
}

impl Output {
    pub fn new(json: bool, threshold: Level) -> Self {
        let interactive = !json && io::stdin().is_terminal() && io::stderr().is_terminal();
        Self {
            json,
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
        if self.json {
            emit(&json!({ "type": "message", "level": level.name(), "text": message }));
            return;
        }
        match level {
            Level::Debug => eprintln!("{message}"),
            Level::Info => println!("{message}"),
            Level::Warning => eprintln!("Warning: {message}"),
            Level::Error => eprintln!("Error: {message}"),
        }
    }

    pub fn result<T: Serialize>(&self, kind: &str, data: &T, human: impl FnOnce() -> String) {
        if self.json {
            emit(&json!({ "type": "result", "kind": kind, "data": data }));
        } else {
            let text = human();
            if !text.is_empty() {
                println!("{}", text.trim_end());
            }
        }
    }

    pub fn json(&self) -> bool {
        self.json
    }

    pub fn stream(&self, stream: &str, text: &str) {
        emit(&json!({ "type": "output", "stream": stream, "text": text }));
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
        let live = !self.json && self.threshold <= Level::Info && io::stderr().is_terminal();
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
    pub fn update(&mut self, done: u64, total: Option<u64>) {
        let step = match total {
            Some(total) if total > 0 => done.saturating_mul(PERCENT) / total,
            _ => done / MEBIBYTE,
        };
        if self.step == Some(step) {
            return;
        }
        self.step = Some(step);
        if self.out.json {
            emit(&json!({ "type": "progress", "task": self.task, "done": done, "total": total }));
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
