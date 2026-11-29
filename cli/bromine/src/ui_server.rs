/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result};
use bromine_path::Dialect;
use bromine_path::host::PathHost;
use serde::Deserialize;
use serde_json::Value;

use crate::output::Output;
use crate::ui_state::UiStateStore;
use crate::websocket::{self, Relay};

const TOKEN_BYTES: usize = 32;
const READ_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_HEADER_BYTES: u64 = 16 * 1024;
const INDEX: &str = "index.html";
const SCHEME: &str = "http://";
const SOCKET_PREFIX: &str = "socket/";
const PATH_APP: &str = "path";
const SCOPE_APP: &str = "scope";
const APPS: [&str; 2] = [PATH_APP, SCOPE_APP];
const HEAD_END: &str = "</head>";
const STATE_ELEMENT_ID: &str = "bromine-state";
const WEBSOCKET: &str = "websocket";
const UPGRADE: &str = "upgrade";

const PLACEHOLDER_POLICY: &str = "default-src 'none'";
const PLACEHOLDER: &str = "<!DOCTYPE html>
<html lang=\"en\">
<head>
<meta charset=\"UTF-8\">
<title>Bromine</title>
</head>
<body>
<h1>Bromine</h1>
<p>The Path and Scope pages are not installed yet. Start <code>bromine ui</code>
with <code>--ui-dir</code> set to a build of <code>ui/dist</code>.</p>
</body>
</html>
";

const CONTENT_TYPES: &[(&str, &str)] = &[
    ("html", "text/html; charset=utf-8"),
    ("js", "text/javascript; charset=utf-8"),
    ("css", "text/css; charset=utf-8"),
    ("json", "application/json"),
    ("png", "image/png"),
    ("svg", "image/svg+xml"),
    ("ttf", "font/ttf"),
    ("md", "text/plain; charset=utf-8"),
    ("txt", "text/plain; charset=utf-8"),
];
const DEFAULT_CONTENT_TYPE: &str = "text/plain; charset=utf-8";

struct Status(u16, &'static str);

const OK: Status = Status(200, "OK");
const FORBIDDEN: Status = Status(403, "Forbidden");
const NOT_FOUND: Status = Status(404, "Not Found");
const METHOD_NOT_ALLOWED: Status = Status(405, "Method Not Allowed");
const BAD_REQUEST: Status = Status(400, "Bad Request");

pub struct UiServer {
    listener: TcpListener,
    port: u16,
    token: String,
    root: Option<PathBuf>,
    project: PathBuf,
    dialect: &'static Dialect,
    state: UiStateStore,
    out: Output,
}

enum Outcome {
    Reply(Response),
    Upgrade { app: &'static str, key: String },
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum FromUi {
    Ready,
    Message { message: Value },
    State { key: String, value: Value },
}

struct AppRelay<'a> {
    app: &'static str,
    path: Option<PathHost>,
    state: &'a UiStateStore,
    out: &'a Output,
}

fn wrap(messages: Vec<String>) -> Vec<String> {
    messages
        .into_iter()
        .map(|message| format!("{{\"kind\":\"message\",\"message\":{message}}}"))
        .collect()
}

impl Relay for AppRelay<'_> {
    fn start(&mut self) -> Vec<String> {
        wrap(self.path.as_mut().map(PathHost::start).unwrap_or_default())
    }

    fn receive(&mut self, text: &str) -> Vec<String> {
        match serde_json::from_str::<FromUi>(text) {
            Ok(FromUi::Message { message }) => wrap(
                self.path
                    .as_mut()
                    .map(|path| path.receive(&message.to_string()))
                    .unwrap_or_default(),
            ),
            Ok(FromUi::State { key, value }) => {
                if let Err(error) = self.state.save(self.app, &key, value) {
                    self.out.warn(&format!("{error:#}"));
                }
                Vec::new()
            }
            Ok(FromUi::Ready) | Err(_) => Vec::new(),
        }
    }

    fn poll(&mut self) -> Vec<String> {
        wrap(self.path.as_mut().map(PathHost::poll).unwrap_or_default())
    }
}

struct Request {
    method: String,
    target: String,
    headers: HashMap<String, String>,
}

struct Response {
    status: Status,
    content_type: &'static str,
    policy: Option<&'static str>,
    body: Vec<u8>,
}

impl Response {
    fn empty(status: Status) -> Self {
        Self {
            status,
            content_type: DEFAULT_CONTENT_TYPE,
            policy: None,
            body: Vec::new(),
        }
    }
}

impl UiServer {
    pub fn bind(
        root: Option<PathBuf>,
        project: PathBuf,
        dialect: &'static Dialect,
        state: UiStateStore,
        out: Output,
    ) -> Result<Self> {
        let root = root
            .map(|root| {
                fs::canonicalize(&root)
                    .with_context(|| format!("cannot open UI directory {}", root.display()))
            })
            .transpose()?;
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .context("cannot listen on a loopback port")?;
        let port = listener.local_addr()?.port();
        Ok(Self {
            listener,
            port,
            token: new_token()?,
            root,
            project,
            dialect,
            state,
            out,
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn url(&self, app: &str) -> String {
        format!("{SCHEME}{}/{}/{app}/", self.host(), self.token)
    }

    pub fn serve(self) -> Result<()> {
        let server = std::sync::Arc::new(self);
        for stream in server.listener.incoming() {
            let Ok(stream) = stream else {
                continue;
            };
            let server = std::sync::Arc::clone(&server);
            thread::spawn(move || server.handle(stream));
        }
        Ok(())
    }

    fn host(&self) -> String {
        format!("{}:{}", Ipv4Addr::LOCALHOST, self.port)
    }

    fn handle(&self, mut stream: TcpStream) {
        let outcome = match stream.peer_addr() {
            Ok(peer) if is_loopback(peer) => self.respond(&stream),
            _ => Outcome::Reply(Response::empty(FORBIDDEN)),
        };
        match outcome {
            Outcome::Reply(response) => {
                let _ = write_response(&mut stream, &response);
            }
            Outcome::Upgrade { app, key } => self.relay(stream, app, &key),
        }
    }

    fn respond(&self, stream: &TcpStream) -> Outcome {
        let reply = |status| Outcome::Reply(Response::empty(status));
        if stream.set_read_timeout(Some(READ_TIMEOUT)).is_err() {
            return reply(BAD_REQUEST);
        }
        let Some(request) = read_request(stream) else {
            return reply(BAD_REQUEST);
        };
        let host = self.host();
        if request.headers.get("host") != Some(&host) {
            return reply(FORBIDDEN);
        }
        let origin = format!("{SCHEME}{host}");
        let given_origin = request.headers.get("origin");
        if given_origin.is_some_and(|given| *given != origin) {
            return reply(FORBIDDEN);
        }
        let Some(rest) = self.strip_token(&request.target) else {
            return reply(NOT_FOUND);
        };
        if request.method != "GET" {
            return reply(METHOD_NOT_ALLOWED);
        }
        if let Some(app) = rest.strip_prefix(SOCKET_PREFIX) {
            let Some(app) = known_app(app) else {
                return reply(NOT_FOUND);
            };
            if given_origin.is_none() {
                return reply(FORBIDDEN);
            }
            return match upgrade_key(&request) {
                Some(key) => Outcome::Upgrade { app, key },
                None => reply(BAD_REQUEST),
            };
        }
        Outcome::Reply(self.file(rest))
    }

    fn relay(&self, mut stream: TcpStream, app: &'static str, key: &str) {
        let path = match app {
            PATH_APP => match PathHost::new(&self.project, self.dialect) {
                Ok(host) => Some(host),
                Err(_) => {
                    let _ = write_response(&mut stream, &Response::empty(NOT_FOUND));
                    return;
                }
            },
            _ => None,
        };
        let mut relay = AppRelay {
            app,
            path,
            state: &self.state,
            out: &self.out,
        };
        let accept = websocket::accept_key(key);
        let head = format!(
            "HTTP/1.1 101 Switching Protocols\r\n\
             Upgrade: {WEBSOCKET}\r\n\
             Connection: Upgrade\r\n\
             Sec-WebSocket-Accept: {accept}\r\n\r\n"
        );
        if stream.write_all(head.as_bytes()).is_err() {
            return;
        }
        let _ = websocket::run(stream, &mut relay);
    }

    fn strip_token<'a>(&self, target: &'a str) -> Option<&'a str> {
        let path = target.split(['?', '#']).next()?;
        let path = path.strip_prefix('/')?;
        let (token, rest) = path.split_once('/')?;
        same_token(token.as_bytes(), self.token.as_bytes()).then_some(rest)
    }

    fn file(&self, rest: &str) -> Response {
        let Some(root) = &self.root else {
            return Response {
                status: OK,
                content_type: content_type(INDEX),
                policy: Some(PLACEHOLDER_POLICY),
                body: PLACEHOLDER.as_bytes().to_vec(),
            };
        };
        let Some(path) = resolve(root, rest) else {
            return Response::empty(NOT_FOUND);
        };
        match fs::read(&path) {
            Ok(body) => Response {
                status: OK,
                content_type: content_type(&path.to_string_lossy()),
                policy: None,
                body: match self.page_app(root, &path) {
                    Some(app) => self.with_state(body, app),
                    None => body,
                },
            },
            Err(_) => Response::empty(NOT_FOUND),
        }
    }

    fn page_app(&self, root: &Path, path: &Path) -> Option<&'static str> {
        let relative = path.strip_prefix(root).ok()?;
        let mut parts = relative.iter();
        let app = known_app(parts.next()?.to_str()?)?;
        let is_index = parts.next()? == INDEX && parts.next().is_none();
        is_index.then_some(app)
    }

    fn with_state(&self, body: Vec<u8>, app: &str) -> Vec<u8> {
        let page = match String::from_utf8(body) {
            Ok(page) => page,
            Err(error) => return error.into_bytes(),
        };
        let state = self.state.load(app).to_string().replace('<', "\\u003c");
        let element = format!(
            "<script id=\"{STATE_ELEMENT_ID}\" type=\"application/json\">{state}</script>\n"
        );
        match page.find(HEAD_END) {
            Some(at) => format!("{}{element}{}", &page[..at], &page[at..]).into_bytes(),
            None => page.into_bytes(),
        }
    }
}

fn known_app(name: &str) -> Option<&'static str> {
    APPS.into_iter().find(|app| *app == name)
}

fn new_token() -> Result<String> {
    let mut bytes = [0u8; TOKEN_BYTES];
    getrandom::getrandom(&mut bytes)
        .map_err(|error| anyhow::anyhow!("no random source: {error}"))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn is_loopback(peer: SocketAddr) -> bool {
    peer.ip().is_loopback()
}

fn same_token(given: &[u8], expected: &[u8]) -> bool {
    given.len() == expected.len()
        && given
            .iter()
            .zip(expected)
            .fold(0u8, |difference, (a, b)| difference | (a ^ b))
            == 0
}

fn read_request(stream: &TcpStream) -> Option<Request> {
    let mut reader = BufReader::new(stream.take(MAX_HEADER_BYTES));
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let mut parts = line.split_whitespace();
    let method = parts.next()?.to_owned();
    let target = parts.next()?.to_owned();
    let mut headers = HashMap::new();
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).ok()? == 0 {
            return None;
        }
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        let (name, value) = header.split_once(':')?;
        headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
    }
    Some(Request {
        method,
        target,
        headers,
    })
}

fn has_token(value: Option<&String>, token: &str) -> bool {
    value.is_some_and(|value| {
        value
            .split(',')
            .any(|part| part.trim().eq_ignore_ascii_case(token))
    })
}

fn upgrade_key(request: &Request) -> Option<String> {
    let headers = &request.headers;
    let upgrades = has_token(headers.get("upgrade"), WEBSOCKET)
        && has_token(headers.get("connection"), UPGRADE)
        && headers.get("sec-websocket-version").map(String::as_str) == Some(websocket::VERSION);
    upgrades
        .then(|| headers.get("sec-websocket-key").cloned())
        .flatten()
        .filter(|key| !key.is_empty())
}

fn resolve(root: &Path, rest: &str) -> Option<PathBuf> {
    let mut path = root.to_path_buf();
    let mut segments = rest.split('/').peekable();
    while let Some(segment) = segments.next() {
        if segment.is_empty() && segments.peek().is_none() {
            path.push(INDEX);
            break;
        }
        let safe = !segment.is_empty()
            && segment != "."
            && segment != ".."
            && !segment.contains(['\\', ':', '%', '\0']);
        if !safe {
            return None;
        }
        path.push(segment);
    }
    if path.is_dir() {
        path.push(INDEX);
    }
    let path = fs::canonicalize(path).ok()?;
    path.starts_with(root).then_some(path)
}

fn content_type(path: &str) -> &'static str {
    let extension = Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default();
    CONTENT_TYPES
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(extension))
        .map_or(DEFAULT_CONTENT_TYPE, |(_, content_type)| content_type)
}

fn write_response(stream: &mut TcpStream, response: &Response) -> std::io::Result<()> {
    let Status(code, reason) = response.status;
    let mut head = format!(
        "HTTP/1.1 {code} {reason}\r\n\
         Content-Type: {}\r\n\
         Content-Length: {}\r\n\
         Cache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\n\
         X-Frame-Options: DENY\r\n\
         Referrer-Policy: no-referrer\r\n\
         Cross-Origin-Resource-Policy: same-origin\r\n\
         Connection: close\r\n",
        response.content_type,
        response.body.len()
    );
    if let Some(policy) = response.policy {
        head.push_str(&format!("Content-Security-Policy: {policy}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(&response.body)?;
    stream.flush()
}
