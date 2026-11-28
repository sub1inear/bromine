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

const TOKEN_BYTES: usize = 32;
const READ_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_HEADER_BYTES: u64 = 16 * 1024;
const INDEX: &str = "index.html";
const SCHEME: &str = "http://";
const SOCKET: &str = "socket";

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
    pub fn bind(root: Option<PathBuf>) -> Result<Self> {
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
        let response = match stream.peer_addr() {
            Ok(peer) if is_loopback(peer) => self.respond(&stream),
            _ => Response::empty(FORBIDDEN),
        };
        let _ = write_response(&mut stream, &response);
    }

    fn respond(&self, stream: &TcpStream) -> Response {
        if stream.set_read_timeout(Some(READ_TIMEOUT)).is_err() {
            return Response::empty(BAD_REQUEST);
        }
        let Some(request) = read_request(stream) else {
            return Response::empty(BAD_REQUEST);
        };
        let host = self.host();
        if request.headers.get("host") != Some(&host) {
            return Response::empty(FORBIDDEN);
        }
        let origin = format!("{SCHEME}{host}");
        if request
            .headers
            .get("origin")
            .is_some_and(|given| *given != origin)
        {
            return Response::empty(FORBIDDEN);
        }
        let Some(rest) = self.strip_token(&request.target) else {
            return Response::empty(NOT_FOUND);
        };
        if request.method != "GET" {
            return Response::empty(METHOD_NOT_ALLOWED);
        }
        self.file(rest)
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
        if rest == SOCKET {
            return Response::empty(NOT_FOUND);
        }
        let Some(path) = resolve(root, rest) else {
            return Response::empty(NOT_FOUND);
        };
        match fs::read(&path) {
            Ok(body) => Response {
                status: OK,
                content_type: content_type(&path.to_string_lossy()),
                policy: None,
                body,
            },
            Err(_) => Response::empty(NOT_FOUND),
        }
    }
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
