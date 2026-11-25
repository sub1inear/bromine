/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::fs;
use std::io::{self, Write};
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::ser::{Formatter, PrettyFormatter};
use serde_json::{Map, Value};

pub const PY_OBJECT: &str = "py/object";
pub const PY_STATE: &str = "py/state";

const INDENT: &[u8] = b"    ";

pub fn unwrap_state(value: Value) -> Result<Value> {
    let Value::Object(mut map) = value else {
        bail!("expected a JSON object");
    };
    match map.remove(PY_STATE) {
        Some(state @ Value::Object(_)) => Ok(state),
        Some(_) => bail!("`{PY_STATE}` is not an object"),
        None => {
            map.remove(PY_OBJECT);
            Ok(Value::Object(map))
        }
    }
}

pub fn wrap_state(class: &str, state: Value) -> Value {
    let mut map = Map::new();
    map.insert(PY_OBJECT.to_owned(), Value::String(class.to_owned()));
    map.insert(PY_STATE.to_owned(), state);
    Value::Object(map)
}

pub fn read<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let text = fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let value =
        serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
    serde_json::from_value(unwrap_state(value)?)
        .with_context(|| format!("decoding {}", path.display()))
}

pub fn encode<T: Serialize>(class: &str, state: &T) -> Result<String> {
    to_string(&wrap_state(class, serde_json::to_value(state)?))
}

pub fn write<T: Serialize>(path: &Path, class: &str, state: &T) -> Result<()> {
    let text = encode(class, state)?;
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
    }
    fs::write(path, text).with_context(|| format!("writing {}", path.display()))
}

pub fn to_string(value: &Value) -> Result<String> {
    let mut out = Vec::new();
    let mut serializer =
        serde_json::Serializer::with_formatter(&mut out, AsciiFormatter::default());
    value.serialize(&mut serializer)?;
    Ok(String::from_utf8(out)?)
}

struct AsciiFormatter(PrettyFormatter<'static>);

impl Default for AsciiFormatter {
    fn default() -> Self {
        Self(PrettyFormatter::with_indent(INDENT))
    }
}

impl Formatter for AsciiFormatter {
    fn write_string_fragment<W: ?Sized + Write>(
        &mut self,
        writer: &mut W,
        fragment: &str,
    ) -> io::Result<()> {
        for c in fragment.chars() {
            if c.is_ascii() {
                writer.write_all(&[c as u8])?;
            } else {
                let mut units = [0u16; 2];
                for unit in c.encode_utf16(&mut units) {
                    write!(writer, "\\u{unit:04x}")?;
                }
            }
        }
        Ok(())
    }

    fn begin_array<W: ?Sized + Write>(&mut self, writer: &mut W) -> io::Result<()> {
        self.0.begin_array(writer)
    }

    fn end_array<W: ?Sized + Write>(&mut self, writer: &mut W) -> io::Result<()> {
        self.0.end_array(writer)
    }

    fn begin_array_value<W: ?Sized + Write>(
        &mut self,
        writer: &mut W,
        first: bool,
    ) -> io::Result<()> {
        self.0.begin_array_value(writer, first)
    }

    fn end_array_value<W: ?Sized + Write>(&mut self, writer: &mut W) -> io::Result<()> {
        self.0.end_array_value(writer)
    }

    fn begin_object<W: ?Sized + Write>(&mut self, writer: &mut W) -> io::Result<()> {
        self.0.begin_object(writer)
    }

    fn end_object<W: ?Sized + Write>(&mut self, writer: &mut W) -> io::Result<()> {
        self.0.end_object(writer)
    }

    fn begin_object_key<W: ?Sized + Write>(
        &mut self,
        writer: &mut W,
        first: bool,
    ) -> io::Result<()> {
        self.0.begin_object_key(writer, first)
    }

    fn begin_object_value<W: ?Sized + Write>(&mut self, writer: &mut W) -> io::Result<()> {
        self.0.begin_object_value(writer)
    }

    fn end_object_value<W: ?Sized + Write>(&mut self, writer: &mut W) -> io::Result<()> {
        self.0.end_object_value(writer)
    }
}
