/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::time::Instant;

use serde::Serialize;

const MAX_RECORD_CHARS: usize = 4096;
const LINE_END: char = '\n';
const CARRIAGE_RETURN: char = '\r';

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stream {
    Stdout,
    Stderr,
    Kernel,
    Host,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, Serialize)]
pub struct LogRecord {
    pub time: f64,
    pub level: Level,
    pub tag: &'static str,
    pub text: String,
    pub truncated: bool,
    pub source: Option<()>,
}

impl Stream {
    const ALL: [Stream; 4] = [Stream::Stdout, Stream::Stderr, Stream::Kernel, Stream::Host];

    fn index(self) -> usize {
        match self {
            Stream::Stdout => 0,
            Stream::Stderr => 1,
            Stream::Kernel => 2,
            Stream::Host => 3,
        }
    }

    fn tag(self) -> &'static str {
        match self {
            Stream::Stdout => "stdout",
            Stream::Stderr => "stderr",
            Stream::Kernel => "kernel",
            Stream::Host => "bromine",
        }
    }

    fn level(self) -> Level {
        match self {
            Stream::Stdout => Level::Info,
            Stream::Host => Level::Warn,
            Stream::Stderr | Stream::Kernel => Level::Error,
        }
    }
}

pub struct TextOutput {
    started: Instant,
    pending: [String; Stream::ALL.len()],
}

fn record(stream: Stream, time: f64, line: &str) -> LogRecord {
    let line = line.strip_suffix(CARRIAGE_RETURN).unwrap_or(line);
    let truncated = line.chars().count() > MAX_RECORD_CHARS;
    let text = if truncated {
        line.chars().take(MAX_RECORD_CHARS).collect()
    } else {
        line.to_owned()
    };
    LogRecord {
        time,
        level: stream.level(),
        tag: stream.tag(),
        text,
        truncated,
        source: None,
    }
}

impl TextOutput {
    pub fn new() -> Self {
        Self {
            started: Instant::now(),
            pending: Default::default(),
        }
    }

    fn now(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    pub fn push(&mut self, stream: Stream, text: &str, at: Instant) -> Vec<LogRecord> {
        let time = at.saturating_duration_since(self.started).as_secs_f64();
        let pending = &mut self.pending[stream.index()];
        pending.push_str(text);
        let Some(end) = pending.rfind(LINE_END) else {
            return Vec::new();
        };
        let complete: String = pending.drain(..=end).collect();
        complete
            .strip_suffix(LINE_END)
            .unwrap_or(&complete)
            .split(LINE_END)
            .map(|line| record(stream, time, line))
            .collect()
    }

    pub fn flush(&mut self) -> Vec<LogRecord> {
        let time = self.now();
        Stream::ALL
            .into_iter()
            .filter_map(|stream| {
                let pending = std::mem::take(&mut self.pending[stream.index()]);
                (!pending.is_empty()).then(|| record(stream, time, &pending))
            })
            .collect()
    }
}

impl Default for TextOutput {
    fn default() -> Self {
        Self::new()
    }
}
