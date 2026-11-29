/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use bromine_path::dialect;
use bromine_path::host::PathHost;
use bromine_scope::ScopeHost;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

const RESPONSE_LENGTH_BITS: u32 = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum App {
    Path,
    Scope,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
enum Call {
    Start {
        app: App,
        project: PathBuf,
        dialect: Option<String>,
    },
    Receive {
        app: App,
        message: serde_json::Value,
    },
    Poll {
        app: App,
    },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
enum Reply {
    Messages(Vec<Box<RawValue>>),
    Error(String),
}

#[derive(Default)]
struct Hosts {
    path: Option<PathHost>,
    scope: Option<ScopeHost>,
}

thread_local! {
    static HOSTS: RefCell<Hosts> = RefCell::new(Hosts::default());
}

impl Hosts {
    fn start(
        &mut self,
        app: App,
        project: &Path,
        dialect: Option<&str>,
    ) -> Result<Vec<String>, String> {
        let dialect = dialect
            .and_then(dialect::named)
            .unwrap_or_else(|| dialect::detect(project));
        let describe = |error: anyhow::Error| format!("{error:#}");
        match app {
            App::Path => {
                let mut host = PathHost::new(project, dialect).map_err(describe)?;
                let messages = host.start();
                self.path = Some(host);
                Ok(messages)
            }
            App::Scope => {
                let mut host = ScopeHost::new(Some(project), dialect).map_err(describe)?;
                let messages = host.start();
                self.scope = Some(host);
                Ok(messages)
            }
        }
    }

    fn receive(&mut self, app: App, message: &str) -> Result<Vec<String>, String> {
        match app {
            App::Path => self.path.as_mut().map(|host| host.receive(message)),
            App::Scope => self.scope.as_mut().map(|host| host.receive(message)),
        }
        .ok_or_else(not_started)
    }

    fn poll(&mut self, app: App) -> Result<Vec<String>, String> {
        match app {
            App::Path => self.path.as_mut().map(PathHost::poll),
            App::Scope => self.scope.as_mut().map(ScopeHost::poll),
        }
        .ok_or_else(not_started)
    }
}

fn not_started() -> String {
    "the host has not started".to_owned()
}

fn handle(request: &str) -> Reply {
    let call = match serde_json::from_str::<Call>(request) {
        Ok(call) => call,
        Err(error) => return Reply::Error(format!("bad request: {error}")),
    };
    let result = HOSTS.with_borrow_mut(|hosts| match call {
        Call::Start {
            app,
            project,
            dialect,
        } => hosts.start(app, &project, dialect.as_deref()),
        Call::Receive { app, message } => hosts.receive(app, &message.to_string()),
        Call::Poll { app } => hosts.poll(app),
    });
    match result {
        Ok(messages) => Reply::Messages(
            messages
                .into_iter()
                .filter_map(|message| RawValue::from_string(message).ok())
                .collect(),
        ),
        Err(error) => Reply::Error(error),
    }
}

fn leak(bytes: Vec<u8>) -> u64 {
    let boxed = bytes.into_boxed_slice();
    let length = boxed.len() as u64;
    let pointer = Box::into_raw(boxed) as *mut u8 as usize as u64;
    (pointer << RESPONSE_LENGTH_BITS) | length
}

#[unsafe(no_mangle)]
pub extern "C" fn bromine_alloc(length: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; length].into_boxed_slice()) as *mut u8
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bromine_free(pointer: *mut u8, length: usize) {
    if !pointer.is_null() {
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(pointer, length)) });
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bromine_call(pointer: *const u8, length: usize) -> u64 {
    let request = unsafe { std::slice::from_raw_parts(pointer, length) };
    let reply = match std::str::from_utf8(request) {
        Ok(request) => handle(request),
        Err(error) => Reply::Error(format!("bad request: {error}")),
    };
    let text = serde_json::to_vec(&reply).unwrap_or_default();
    leak(text)
}
