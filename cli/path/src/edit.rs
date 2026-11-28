/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::dialect::{Argument, Dialect};
use crate::model::{DriveSide, MotionKind, Route, Segment, Target, TextRange};
use crate::parse;
use crate::units::{self, DEFAULT_ANGLE_UNIT, DEFAULT_LENGTH_UNIT};

const NEWLINE: char = '\n';
const CARRIAGE_RETURN: char = '\r';
const CRLF: &str = "\r\n";
const LF: &str = "\n";
const SIDE_SCOPE: &str = "DriveSide::";
const LEFT: &str = "Left";
const RIGHT: &str = "Right";

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Edit {
    MoveWaypoint {
        segment: usize,
        x: f64,
        y: f64,
    },
    SetHeading {
        segment: usize,
        heading: f64,
    },
    Insert {
        after: usize,
        kind: MotionKind,
        #[serde(default)]
        asynchronous: bool,
        x: Option<f64>,
        y: Option<f64>,
        heading: Option<f64>,
        side: Option<DriveSide>,
    },
    Delete {
        segment: usize,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Position {
    pub line: usize,
    pub character: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Range {
    pub start: Position,
    pub end: Position,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextEdit {
    pub start: usize,
    pub end: usize,
    pub range: Range,
    pub new_text: String,
}

fn position(source: &str, offset: usize) -> Position {
    let before = &source[..offset];
    let line_start = before.rfind(NEWLINE).map_or(0, |index| index + 1);
    Position {
        line: before.matches(NEWLINE).count(),
        character: before[line_start..].encode_utf16().count(),
    }
}

pub(crate) fn line_break(source: &str) -> &'static str {
    if source.contains(CRLF) { CRLF } else { LF }
}

pub(crate) fn text_edit(source: &str, start: usize, end: usize, new_text: String) -> TextEdit {
    TextEdit {
        start,
        end,
        range: Range {
            start: position(source, start),
            end: position(source, end),
        },
        new_text,
    }
}

fn replace(source: &str, range: TextRange, new_text: String) -> TextEdit {
    text_edit(source, range.start, range.end, new_text)
}

pub fn apply_edits(source: &str, edits: &[TextEdit]) -> String {
    let mut ordered: Vec<&TextEdit> = edits.iter().collect();
    ordered.sort_by_key(|edit| std::cmp::Reverse(edit.start));
    let mut text = source.to_owned();
    for edit in ordered {
        text.replace_range(edit.start..edit.end, &edit.new_text);
    }
    text
}

fn segment(route: &Route, index: usize) -> Result<&Segment> {
    route
        .segments()
        .nth(index)
        .with_context(|| format!("{} has no segment {index}", route.name))
}

fn editable(route: &Route, index: usize) -> Result<&Segment> {
    let segment = segment(route, index)?;
    if !segment.editable {
        bail!(
            "segment {index} of {} is read-only in the source",
            route.name
        );
    }
    Ok(segment)
}

pub fn edit(source: &str, dialect: &Dialect, route: &Route, edit: &Edit) -> Result<Vec<TextEdit>> {
    match edit {
        Edit::MoveWaypoint { segment, x, y } => move_waypoint(source, route, *segment, *x, *y),
        Edit::SetHeading { segment, heading } => set_heading(source, route, *segment, *heading),
        Edit::Delete { segment } => delete(source, route, *segment),
        Edit::Insert {
            after,
            kind,
            asynchronous,
            x,
            y,
            heading,
            side,
        } => {
            let anchor = segment(route, *after)?;
            let motion = NewMotion {
                kind: *kind,
                asynchronous: *asynchronous,
                x: *x,
                y: *y,
                heading: *heading,
                side: *side,
            };
            let indent = parse::line_indent(source, anchor.statement.start);
            let text = format!(
                "{}{indent}{};",
                line_break(source),
                motion.call(dialect, &anchor.receiver, &anchor.access)?
            );
            let end = anchor.statement.end;
            Ok(vec![text_edit(source, end, end, text)])
        }
    }
}

pub(crate) struct NewMotion {
    pub kind: MotionKind,
    pub asynchronous: bool,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub heading: Option<f64>,
    pub side: Option<DriveSide>,
}

impl NewMotion {
    pub fn call(&self, dialect: &Dialect, receiver: &str, access: &str) -> Result<String> {
        let call = dialect
            .function(self.kind, self.asynchronous)
            .with_context(|| format!("the {} dialect has no such motion", dialect.name))?;
        let (x, y, heading) = (self.x, self.y, self.heading);
        let mut arguments = Vec::new();
        for role in call.arguments {
            let argument = match role {
                Argument::Point => point(x, y)?,
                Argument::Pose => pose(x, y, heading)?,
                Argument::PointOrPose if self.kind == MotionKind::MoveToPose => {
                    pose(x, y, heading)?
                }
                Argument::PointOrPose => point(x, y)?,
                Argument::Angle => angle(heading)?,
                Argument::Side => side_argument(self.side),
                Argument::Settings => break,
            };
            arguments.push(argument);
        }
        Ok(format!(
            "{receiver}{access}{}({})",
            call.function,
            arguments.join(", ")
        ))
    }
}

fn required(value: Option<f64>, name: &str) -> Result<f64> {
    value.with_context(|| format!("the new segment needs {name}"))
}

fn point(x: Option<f64>, y: Option<f64>) -> Result<String> {
    Ok(format!(
        "{{{}, {}}}",
        units::length_literal(required(x, "x")?, DEFAULT_LENGTH_UNIT),
        units::length_literal(required(y, "y")?, DEFAULT_LENGTH_UNIT)
    ))
}

fn pose(x: Option<f64>, y: Option<f64>, heading: Option<f64>) -> Result<String> {
    Ok(format!(
        "{{{}, {}, {}}}",
        units::length_literal(required(x, "x")?, DEFAULT_LENGTH_UNIT),
        units::length_literal(required(y, "y")?, DEFAULT_LENGTH_UNIT),
        units::angle_literal(required(heading, "a heading")?, DEFAULT_ANGLE_UNIT)
    ))
}

fn angle(heading: Option<f64>) -> Result<String> {
    Ok(units::angle_literal(
        required(heading, "a heading")?,
        DEFAULT_ANGLE_UNIT,
    ))
}

fn side_argument(side: Option<DriveSide>) -> String {
    let name = match side.unwrap_or(DriveSide::Left) {
        DriveSide::Left => LEFT,
        DriveSide::Right => RIGHT,
    };
    format!("{SIDE_SCOPE}{name}")
}

fn move_waypoint(
    source: &str,
    route: &Route,
    index: usize,
    x: f64,
    y: f64,
) -> Result<Vec<TextEdit>> {
    let segment = editable(route, index)?;
    let (old_x, old_y) = match &segment.target {
        Some(Target::Point { x, y } | Target::Pose { x, y, .. }) => (x, y),
        _ => bail!("segment {index} of {} has no position", route.name),
    };
    Ok(vec![
        replace(source, old_x.range, units::length_literal(x, old_x.unit)),
        replace(source, old_y.range, units::length_literal(y, old_y.unit)),
    ])
}

fn set_heading(source: &str, route: &Route, index: usize, heading: f64) -> Result<Vec<TextEdit>> {
    let segment = editable(route, index)?;
    let old = match &segment.target {
        Some(Target::Pose { heading, .. }) => heading,
        Some(Target::Angle { angle }) => angle,
        _ => bail!("segment {index} of {} has no heading", route.name),
    };
    Ok(vec![replace(
        source,
        old.range,
        units::angle_literal(heading, old.unit),
    )])
}

fn delete(source: &str, route: &Route, index: usize) -> Result<Vec<TextEdit>> {
    let segment = editable(route, index)?;
    let statement = segment.statement;
    let line_start = source[..statement.start]
        .rfind(NEWLINE)
        .map_or(0, |index| index + 1);
    let rest = &source[statement.end..];
    let line_end = rest
        .find(NEWLINE)
        .map_or(source.len(), |index| statement.end + index + 1);
    let alone = source[line_start..statement.start].trim().is_empty()
        && source[statement.end..line_end]
            .trim_end_matches([NEWLINE, CARRIAGE_RETURN])
            .trim()
            .is_empty();
    let (start, end) = if alone {
        (line_start, line_end)
    } else {
        (statement.start, statement.end)
    };
    Ok(vec![text_edit(source, start, end, String::new())])
}
