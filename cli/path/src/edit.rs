/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::dialect::{Argument, Dialect};
use crate::import;
use crate::model::{DriveSide, MotionKind, Route, Segment, Target, TextRange};
use crate::parse;

const NEWLINE: char = '\n';
const CARRIAGE_RETURN: char = '\r';
const CRLF: &str = "\r\n";
const LF: &str = "\n";
const EMPTY_SETTINGS: &str = "{}";
const SYNCHRONOUS: &str = "false";
const LINE_COMMENT: &str = "//";
const LINE_CONTINUATION: char = '\\';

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
    SetDistance {
        segment: usize,
        distance: f64,
    },
    Insert {
        after: usize,
        kind: MotionKind,
        #[serde(default)]
        asynchronous: bool,
        x: Option<f64>,
        y: Option<f64>,
        heading: Option<f64>,
        distance: Option<f64>,
        side: Option<DriveSide>,
    },
    Delete {
        segment: usize,
    },
    Import {
        data: String,
        path: Option<String>,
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

pub(crate) fn insertion_point(source: &str, end: usize) -> usize {
    let line = source[end..].split(NEWLINE).next().unwrap_or_default();
    let line = line.trim_end();
    if line.trim_start().starts_with(LINE_COMMENT) && !line.ends_with(LINE_CONTINUATION) {
        end + line.len()
    } else {
        end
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
        Edit::MoveWaypoint { segment, x, y } => {
            move_waypoint(source, dialect, route, *segment, *x, *y)
        }
        Edit::SetHeading { segment, heading } => {
            set_heading(source, dialect, route, *segment, *heading)
        }
        Edit::SetDistance { segment, distance } => {
            set_distance(source, dialect, route, *segment, *distance)
        }
        Edit::Delete { segment } => delete(source, route, *segment),
        Edit::Import { data, path } => {
            import::import(source, dialect, route, data, path.as_deref())
        }
        Edit::Insert {
            after,
            kind,
            asynchronous,
            x,
            y,
            heading,
            distance,
            side,
        } => {
            let anchor = segment(route, *after)?;
            let motion = NewMotion {
                kind: *kind,
                asynchronous: *asynchronous,
                x: *x,
                y: *y,
                heading: *heading,
                distance: *distance,
                side: *side,
            };
            let indent = parse::line_indent(source, anchor.statement.start);
            let line_break = line_break(source);
            let lines = motion.statements(dialect, &anchor.receiver, &anchor.access)?;
            let text: String = lines
                .iter()
                .map(|line| format!("{line_break}{indent}{line}"))
                .collect();
            let end = insertion_point(source, anchor.wait.unwrap_or(anchor.statement).end);
            Ok(vec![text_edit(source, end, end, text)])
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct NewMotion {
    pub kind: MotionKind,
    pub asynchronous: bool,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub heading: Option<f64>,
    pub distance: Option<f64>,
    pub side: Option<DriveSide>,
}

struct Written {
    text: String,
    optional: bool,
}

fn required(value: Option<f64>, name: &str) -> Result<f64> {
    value.with_context(|| format!("the new segment needs {name}"))
}

impl NewMotion {
    pub fn statements(
        &self,
        dialect: &Dialect,
        receiver: &str,
        access: &str,
    ) -> Result<Vec<String>> {
        let call = dialect
            .function(self.kind, self.asynchronous)
            .with_context(|| format!("the {} dialect has no such motion", dialect.name))?;
        let mut arguments: Vec<Written> = Vec::new();
        let mut asynchronous = call.asynchronous;
        for role in call.arguments {
            let written = |text: String| Written {
                text,
                optional: false,
            };
            let argument = match role {
                Argument::X => written(self.x_literal(dialect)?),
                Argument::Y => written(self.y_literal(dialect)?),
                Argument::Heading | Argument::Angle => written(self.heading_literal(dialect)?),
                Argument::Distance => written(self.distance_literal(dialect)?),
                Argument::Point => written(self.point(dialect)?),
                Argument::Pose => written(self.pose(dialect)?),
                Argument::PointOrPose => written(self.point_or_pose(dialect)?),
                Argument::Odom(tail) => {
                    written(format!("{{{}, {tail}}}", self.point_or_pose(dialect)?))
                }
                Argument::Side => written(self.side(dialect).to_owned()),
                Argument::Fixed(text) => written((*text).to_owned()),
                Argument::Settings => Written {
                    text: EMPTY_SETTINGS.to_owned(),
                    optional: true,
                },
                Argument::Async if self.asynchronous => break,
                Argument::Async => {
                    asynchronous = false;
                    written(SYNCHRONOUS.to_owned())
                }
                Argument::Rest => break,
            };
            arguments.push(argument);
        }
        while arguments.last().is_some_and(|argument| argument.optional) {
            arguments.pop();
        }
        let arguments: Vec<String> = arguments
            .into_iter()
            .map(|argument| argument.text)
            .collect();
        let mut statements = vec![format!(
            "{receiver}{access}{}({});",
            call.function,
            arguments.join(", ")
        )];
        if asynchronous
            && !self.asynchronous
            && let Some(wait) = dialect.wait
        {
            statements.push(format!("{receiver}{access}{wait}();"));
        }
        Ok(statements)
    }

    fn x_literal(&self, dialect: &Dialect) -> Result<String> {
        let units = dialect.units;
        Ok(units.length_literal(required(self.x, "x")?, units.length))
    }

    fn y_literal(&self, dialect: &Dialect) -> Result<String> {
        let units = dialect.units;
        Ok(units.length_literal(required(self.y, "y")?, units.length))
    }

    fn heading_literal(&self, dialect: &Dialect) -> Result<String> {
        let units = dialect.units;
        Ok(units.angle_literal(required(self.heading, "a heading")?, units.angle))
    }

    fn distance_literal(&self, dialect: &Dialect) -> Result<String> {
        let units = dialect.units;
        Ok(units.length_literal(required(self.distance, "a distance")?, units.length))
    }

    fn point(&self, dialect: &Dialect) -> Result<String> {
        Ok(format!(
            "{{{}, {}}}",
            self.x_literal(dialect)?,
            self.y_literal(dialect)?
        ))
    }

    fn pose(&self, dialect: &Dialect) -> Result<String> {
        Ok(format!(
            "{{{}, {}, {}}}",
            self.x_literal(dialect)?,
            self.y_literal(dialect)?,
            self.heading_literal(dialect)?
        ))
    }

    fn point_or_pose(&self, dialect: &Dialect) -> Result<String> {
        if self.kind == MotionKind::MoveToPose {
            self.pose(dialect)
        } else {
            self.point(dialect)
        }
    }

    fn side(&self, dialect: &Dialect) -> &'static str {
        match self.side.unwrap_or(DriveSide::Left) {
            DriveSide::Left => dialect.sides.left,
            DriveSide::Right => dialect.sides.right,
        }
    }
}

fn move_waypoint(
    source: &str,
    dialect: &Dialect,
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
    let units = dialect.units;
    Ok(vec![
        replace(source, old_x.range, units.length_literal(x, old_x.unit)),
        replace(source, old_y.range, units.length_literal(y, old_y.unit)),
    ])
}

fn set_heading(
    source: &str,
    dialect: &Dialect,
    route: &Route,
    index: usize,
    heading: f64,
) -> Result<Vec<TextEdit>> {
    let segment = editable(route, index)?;
    let old = match &segment.target {
        Some(Target::Pose { heading, .. }) => heading,
        Some(Target::Angle { angle }) => angle,
        _ => bail!("segment {index} of {} has no heading", route.name),
    };
    Ok(vec![replace(
        source,
        old.range,
        dialect.units.angle_literal(heading, old.unit),
    )])
}

fn set_distance(
    source: &str,
    dialect: &Dialect,
    route: &Route,
    index: usize,
    distance: f64,
) -> Result<Vec<TextEdit>> {
    let segment = editable(route, index)?;
    let Some(Target::Distance { distance: old }) = &segment.target else {
        bail!("segment {index} of {} has no distance", route.name);
    };
    Ok(vec![replace(
        source,
        old.range,
        dialect.units.length_literal(distance, old.unit),
    )])
}

fn delete(source: &str, route: &Route, index: usize) -> Result<Vec<TextEdit>> {
    let segment = editable(route, index)?;
    let first = segment.statement.start;
    let last = segment.wait.unwrap_or(segment.statement).end;
    let line_start = source[..first].rfind(NEWLINE).map_or(0, |index| index + 1);
    let rest = &source[last..];
    let line_end = rest
        .find(NEWLINE)
        .map_or(source.len(), |index| last + index + 1);
    let alone = source[line_start..first].trim().is_empty()
        && source[last..line_end]
            .trim_end_matches([NEWLINE, CARRIAGE_RETURN])
            .trim()
            .is_empty();
    let (start, end) = if alone {
        (line_start, line_end)
    } else {
        (first, last)
    };
    Ok(vec![text_edit(source, start, end, String::new())])
}
