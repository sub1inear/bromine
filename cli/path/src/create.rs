/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::path::Path;

use anyhow::{Result, bail};
use serde::Deserialize;

use crate::dialect::Dialect;
use crate::edit::{self, NewMotion, TextEdit};
use crate::model::MotionKind;
use crate::parse;

const DEFAULT_RECEIVER: &str = "chassis";
const DEFAULT_ACCESS: &str = ".";
const DEFAULT_INDENT: &str = "    ";
const RETURN_TYPE: &str = "void";
const IDENTIFIER_START: char = '_';
const KEYWORDS: &[&str] = &[
    "alignas",
    "alignof",
    "and",
    "and_eq",
    "asm",
    "auto",
    "bitand",
    "bitor",
    "bool",
    "break",
    "case",
    "catch",
    "char",
    "char8_t",
    "char16_t",
    "char32_t",
    "class",
    "compl",
    "concept",
    "const",
    "consteval",
    "constexpr",
    "constinit",
    "const_cast",
    "continue",
    "co_await",
    "co_return",
    "co_yield",
    "decltype",
    "default",
    "delete",
    "do",
    "double",
    "dynamic_cast",
    "else",
    "enum",
    "explicit",
    "export",
    "extern",
    "false",
    "float",
    "for",
    "friend",
    "goto",
    "if",
    "inline",
    "int",
    "long",
    "mutable",
    "namespace",
    "new",
    "noexcept",
    "not",
    "not_eq",
    "nullptr",
    "operator",
    "or",
    "or_eq",
    "private",
    "protected",
    "public",
    "register",
    "reinterpret_cast",
    "requires",
    "return",
    "short",
    "signed",
    "sizeof",
    "static",
    "static_assert",
    "static_cast",
    "struct",
    "switch",
    "template",
    "this",
    "thread_local",
    "throw",
    "true",
    "try",
    "typedef",
    "typeid",
    "typename",
    "union",
    "unsigned",
    "using",
    "virtual",
    "void",
    "volatile",
    "wchar_t",
    "while",
    "xor",
    "xor_eq",
];

#[derive(Debug, Clone, Default, Deserialize)]
pub struct NewRoute {
    pub name: String,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default)]
    pub heading: f64,
}

fn is_identifier(name: &str) -> bool {
    let mut characters = name.chars();
    characters
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == IDENTIFIER_START)
        && characters.all(|rest| rest.is_ascii_alphanumeric() || rest == IDENTIFIER_START)
        && !KEYWORDS.contains(&name)
}

fn separator(source: &str, line_break: &str) -> String {
    let blank_line = line_break.repeat(2);
    if source.trim().is_empty() || source.ends_with(&blank_line) {
        String::new()
    } else if source.ends_with(line_break) {
        line_break.to_owned()
    } else {
        blank_line
    }
}

pub fn create(
    source: &str,
    file: &Path,
    dialect: &Dialect,
    route: &NewRoute,
) -> Result<Vec<TextEdit>> {
    let name = route.name.trim();
    if !is_identifier(name) {
        bail!("{name:?} is not a valid C++ function name");
    }
    let functions = parse::functions(source)?;
    if functions.iter().any(|function| function.name == name) {
        bail!("{} already defines {name}", file.display());
    }
    let existing = parse::routes(source, file, dialect)?;
    let (receiver, access) = existing
        .iter()
        .flat_map(|route| route.segments())
        .next()
        .map_or((DEFAULT_RECEIVER, DEFAULT_ACCESS), |segment| {
            (segment.receiver.as_str(), segment.access.as_str())
        });
    let line_break = edit::line_break(source);
    let style = functions.last();
    let indent = functions
        .iter()
        .rev()
        .find_map(|function| function.indent.as_deref())
        .unwrap_or(DEFAULT_INDENT);
    let open = if style.is_some_and(|function| function.brace_on_own_line) {
        format!("{line_break}{{")
    } else {
        " {".to_owned()
    };
    let start = NewMotion {
        kind: MotionKind::SetPose,
        asynchronous: false,
        x: Some(route.x),
        y: Some(route.y),
        heading: Some(route.heading),
        distance: None,
        side: None,
    };
    let body: String = start
        .statements(dialect, receiver, access)?
        .iter()
        .map(|line| format!("{indent}{line}{line_break}"))
        .collect();
    let text = format!(
        "{}{RETURN_TYPE} {name}(){open}{line_break}{body}}}{line_break}",
        separator(source, line_break),
    );
    let end = source.len();
    Ok(vec![edit::text_edit(source, end, end, text)])
}
