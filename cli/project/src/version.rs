/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::cmp::Ordering;
use std::fmt;
use std::str::FromStr;

use anyhow::{Context, Result, anyhow, bail};
use semver::{BuildMetadata, Prerelease, Version};

const AND: char = ',';
const OR: &str = "||";
const WILDCARDS: [&str; 3] = ["*", "x", "X"];
const OPERATORS: [&str; 10] = ["<=", ">=", "==", "!=", "~=", "<", ">", "=", "^", "~"];

pub fn coerce(text: &str) -> Result<Version> {
    let text = text.trim();
    let numeric_end = numeric_prefix_len(text);
    if numeric_end == 0 {
        bail!("invalid version `{text}`");
    }
    let mut parts = text[..numeric_end]
        .split('.')
        .map(|part| {
            part.parse::<u64>()
                .with_context(|| format!("invalid version `{text}`"))
        })
        .collect::<Result<Vec<_>>>()?;
    parts.resize(3, 0);

    let rest: String = text[numeric_end..]
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "+.-".contains(c) {
                c
            } else {
                '-'
            }
        })
        .collect();
    let (prerelease, build) = match rest.chars().next() {
        None => ("", ""),
        Some('+' | '.') => ("", &rest[1..]),
        Some('-') => rest[1..].split_once('+').unwrap_or((&rest[1..], "")),
        Some(_) => rest.split_once('+').unwrap_or((&rest, "")),
    };

    Ok(Version {
        major: parts[0],
        minor: parts[1],
        patch: parts[2],
        pre: Prerelease::new(prerelease).with_context(|| format!("invalid version `{text}`"))?,
        build: BuildMetadata::new(&build.replace('+', "."))
            .with_context(|| format!("invalid version `{text}`"))?,
    })
}

fn numeric_prefix_len(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut end = 0;
    for component in 0..3 {
        let start = if component == 0 { 0 } else { end + 1 };
        if component > 0 && bytes.get(end) != Some(&b'.') {
            break;
        }
        let digits = bytes[start.min(bytes.len())..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
        if digits == 0 {
            break;
        }
        end = start + digits;
    }
    end
}

pub fn precedence(a: &Version, b: &Version) -> Ordering {
    (a.major, a.minor, a.patch, &a.pre).cmp(&(b.major, b.minor, b.patch, &b.pre))
}

pub fn newest(a: &Version, b: &Version) -> Ordering {
    precedence(a, b).then_with(|| a.build.cmp(&b.build))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spec {
    text: String,
    alternatives: Vec<Vec<Requirement>>,
}

impl Spec {
    pub fn any() -> Self {
        Self {
            text: String::new(),
            alternatives: vec![Vec::new()],
        }
    }

    pub fn exact(version: &Version) -> Self {
        Self {
            text: format!("=={version}"),
            alternatives: vec![vec![Requirement::All(vec![
                Range::new(Op::Eq, version.clone()).with_strict_build(),
            ])]],
        }
    }

    pub fn matches(&self, version: &Version) -> bool {
        self.alternatives
            .iter()
            .any(|clauses| clauses.iter().all(|clause| clause.matches(version)))
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }
}

impl FromStr for Spec {
    type Err = anyhow::Error;

    fn from_str(text: &str) -> Result<Self> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Ok(Self::any());
        }
        let alternatives = trimmed
            .split(OR)
            .map(|block| {
                block
                    .split(AND)
                    .map(parse_clause)
                    .collect::<Result<Vec<_>>>()
            })
            .collect::<Result<Vec<_>>>()
            .with_context(|| format!("invalid version range `{trimmed}`"))?;
        Ok(Self {
            text: trimmed.to_owned(),
            alternatives,
        })
    }
}

impl fmt::Display for Spec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Requirement {
    All(Vec<Range>),
    Any(Vec<Range>),
}

impl Requirement {
    fn matches(&self, version: &Version) -> bool {
        match self {
            Self::All(ranges) => ranges.iter().all(|range| range.matches(version)),
            Self::Any(ranges) => ranges.iter().any(|range| range.matches(version)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Eq,
    Neq,
    Gt,
    Gte,
    Lt,
    Lte,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Range {
    op: Op,
    target: Version,
    any_prerelease: bool,
    strict_build: bool,
}

impl Range {
    fn new(op: Op, target: Version) -> Self {
        Self {
            op,
            target,
            any_prerelease: false,
            strict_build: false,
        }
    }

    fn with_any_prerelease(mut self) -> Self {
        self.any_prerelease = true;
        self
    }

    fn with_strict_build(mut self) -> Self {
        self.strict_build = true;
        self
    }

    fn matches(&self, version: &Version) -> bool {
        let order = precedence(version, &self.target);
        let same_release = (version.major, version.minor, version.patch)
            == (self.target.major, self.target.minor, self.target.patch);
        let excluded_prerelease = !self.any_prerelease
            && !version.pre.is_empty()
            && self.target.pre.is_empty()
            && same_release;
        let equal =
            order == Ordering::Equal && (!self.strict_build || version.build == self.target.build);
        match self.op {
            Op::Eq => equal,
            Op::Neq => !excluded_prerelease && !equal,
            Op::Gt => order == Ordering::Greater,
            Op::Gte => order != Ordering::Less,
            Op::Lt => !excluded_prerelease && order == Ordering::Less,
            Op::Lte => order != Ordering::Greater,
        }
    }
}

struct Clause<'a> {
    op: &'a str,
    major: Option<u64>,
    minor: Option<u64>,
    patch: Option<u64>,
    prerelease: Option<&'a str>,
    build: Option<&'a str>,
}

impl Clause<'_> {
    fn target(&self) -> Result<Version> {
        Ok(Version {
            major: self.major.unwrap_or(0),
            minor: self.minor.unwrap_or(0),
            patch: self.patch.unwrap_or(0),
            pre: Prerelease::new(self.prerelease.unwrap_or(""))?,
            build: BuildMetadata::new(self.build.unwrap_or(""))?,
        })
    }

    fn is_partial(&self) -> bool {
        self.minor.is_none() || self.patch.is_none()
    }
}

fn parse_clause(text: &str) -> Result<Requirement> {
    let mut clause = split_clause(text.trim())?;
    if !matches!(clause.op, "" | "=" | "==" | "!=") {
        clause.build = None;
    }
    let target = clause.target()?;
    let next_major = Version::new(target.major + 1, 0, 0);
    let next_minor = Version::new(target.major, target.minor + 1, 0);
    let next_patch = Version::new(target.major, target.minor, target.patch + 1);
    let between =
        |low: Version, high: Version| vec![Range::new(Op::Gte, low), Range::new(Op::Lt, high)];
    let outside =
        |low: Version, high: Version| vec![Range::new(Op::Lt, low), Range::new(Op::Gte, high)];

    if clause.major.is_none() {
        return match clause.op {
            "" | "=" | "==" | ">=" => Ok(Requirement::All(vec![Range::new(Op::Gte, target)])),
            _ => bail!("`{text}`: wildcards need `==` or `>=`"),
        };
    }
    if clause.is_partial() && (clause.prerelease.is_some() || clause.build.is_some()) {
        bail!("`{text}`: a partial version cannot carry a prerelease or build");
    }
    if clause.op == "!=" && clause.is_partial() {
        let high = if clause.minor.is_none() {
            next_major
        } else {
            next_minor
        };
        return Ok(Requirement::Any(outside(target, high)));
    }
    Ok(Requirement::All(match clause.op {
        "^" => {
            let high = if target.major > 0 || clause.minor.is_none() {
                next_major
            } else if target.minor > 0 || clause.patch.is_none() {
                next_minor
            } else {
                next_patch
            };
            between(target, high)
        }
        "~" => between(
            target,
            if clause.minor.is_none() {
                next_major
            } else {
                next_minor
            },
        ),
        "~=" => between(
            target,
            if clause.is_partial() {
                next_major
            } else {
                next_minor
            },
        ),
        "" | "=" | "==" => match (clause.minor, clause.patch) {
            (None, _) => between(target, next_major),
            (_, None) => between(target, next_minor),
            _ if clause.build.is_some() => vec![Range::new(Op::Eq, target).with_strict_build()],
            _ => vec![Range::new(Op::Eq, target)],
        },
        "!=" if clause.prerelease == Some("") => {
            vec![Range::new(Op::Neq, target).with_any_prerelease()]
        }
        "!=" if clause.build.is_some() => vec![
            Range::new(Op::Neq, target)
                .with_any_prerelease()
                .with_strict_build(),
        ],
        "!=" => vec![Range::new(Op::Neq, target)],
        ">" => match (clause.minor, clause.patch) {
            (None, _) => vec![Range::new(Op::Gte, next_major)],
            (_, None) => vec![Range::new(Op::Gte, next_minor)],
            _ => vec![Range::new(Op::Gt, target)],
        },
        ">=" => vec![Range::new(Op::Gte, target)],
        "<" if clause.prerelease == Some("") => {
            vec![Range::new(Op::Lt, target).with_any_prerelease()]
        }
        "<" => vec![Range::new(Op::Lt, target)],
        "<=" => match (clause.minor, clause.patch) {
            (None, _) => vec![Range::new(Op::Lt, next_major)],
            (_, None) => vec![Range::new(Op::Lt, next_minor)],
            _ => vec![Range::new(Op::Lte, target)],
        },
        op => bail!("`{text}`: unknown operator `{op}`"),
    }))
}

fn split_clause(text: &str) -> Result<Clause<'_>> {
    let op = OPERATORS
        .iter()
        .find(|op| text.starts_with(**op))
        .copied()
        .unwrap_or("");
    let rest = text[op.len()..].trim_start();
    let (rest, build) = match rest.split_once('+') {
        Some((rest, build)) => (rest, Some(build)),
        None => (rest, None),
    };
    let (numbers, prerelease) = match rest.split_once('-') {
        Some((numbers, prerelease)) => (numbers, Some(prerelease)),
        None => (rest, None),
    };

    let mut components = numbers.split('.');
    let mut next = || -> Result<Option<u64>> {
        match components.next() {
            None => Ok(None),
            Some(part) if WILDCARDS.contains(&part) => Ok(None),
            Some(part) => part
                .parse()
                .map(Some)
                .map_err(|_| anyhow!("`{text}`: invalid number `{part}`")),
        }
    };
    let major = next()?;
    let minor = major.and(next()?);
    let patch = minor.and(next()?);
    if components.next().is_some() {
        bail!("`{text}`: too many version components");
    }
    Ok(Clause {
        op,
        major,
        minor,
        patch,
        prerelease,
        build,
    })
}
