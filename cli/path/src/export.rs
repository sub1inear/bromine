/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::dialect::{self, Dialect};
use crate::edit::NewMotion;
use crate::model::{DriveSide, Item, MotionKind, Route, Segment, Target, TextRange};
use crate::units::{LITERAL_DECIMALS, number};

pub const TEMPLATE_SUFFIX: &str = ".path-template.json";

const FULL_TURN: f64 = 360.0;
const HALF_TURN: f64 = 180.0;
const PLACEHOLDER_START: &str = "${";
const PLACEHOLDER_END: char = '}';
const LINE_BREAK: &str = "\n";
const LEFT: &str = "left";
const RIGHT: &str = "right";
const TRUE: &str = "true";
const FALSE: &str = "false";

const X: &str = "x";
const Y: &str = "y";
const HEADING: &str = "heading";
const ANGLE: &str = "angle";
const DISTANCE: &str = "distance";
const SIDE: &str = "side";
const ASYNC: &str = "async";
const CODE: &str = "code";

fn default_decimals() -> usize {
    LITERAL_DECIMALS
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Template {
    #[serde(rename = "$schema", default)]
    _schema: Option<String>,
    #[serde(default = "default_decimals")]
    pub decimals: usize,
    #[serde(default)]
    pub motions: HashMap<MotionKind, String>,
    pub marker: Option<String>,
}

fn kind_name(kind: MotionKind) -> String {
    serde_json::to_value(kind)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn placeholders(kind: MotionKind) -> &'static [&'static str] {
    match kind {
        MotionKind::SetPose | MotionKind::MoveToPose => &[X, Y, HEADING, ASYNC],
        MotionKind::MoveToPoint | MotionKind::TurnToPoint => &[X, Y, ASYNC],
        MotionKind::SwingToPoint => &[X, Y, SIDE, ASYNC],
        MotionKind::TurnToAngle => &[HEADING, ASYNC],
        MotionKind::SwingToAngle => &[HEADING, SIDE, ASYNC],
        MotionKind::TurnBy => &[ANGLE, ASYNC],
        MotionKind::SwingBy => &[ANGLE, SIDE, ASYNC],
        MotionKind::DriveBy => &[DISTANCE, ASYNC],
    }
}

fn names(template: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = template;
    while let Some(start) = rest.find(PLACEHOLDER_START) {
        let after = &rest[start + PLACEHOLDER_START.len()..];
        let Some(end) = after.find(PLACEHOLDER_END) else {
            break;
        };
        found.push(&after[..end]);
        rest = &after[end + 1..];
    }
    found
}

fn fill(template: &str, values: &[(&str, String)]) -> String {
    let mut text = template.to_owned();
    for (name, value) in values {
        text = text.replace(
            &format!("{PLACEHOLDER_START}{name}{PLACEHOLDER_END}"),
            value,
        );
    }
    text
}

fn check(label: &str, template: &str, allowed: &[&str]) -> Result<()> {
    let unknown: Vec<&str> = names(template)
        .into_iter()
        .filter(|name| !allowed.contains(name))
        .collect();
    if !unknown.is_empty() {
        bail!(
            "{label} cannot use {}; it has {}",
            unknown
                .iter()
                .map(|name| format!("{PLACEHOLDER_START}{name}{PLACEHOLDER_END}"))
                .collect::<Vec<_>>()
                .join(", "),
            allowed
                .iter()
                .map(|name| format!("{PLACEHOLDER_START}{name}{PLACEHOLDER_END}"))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    Ok(())
}

impl Template {
    pub fn read(file: &Path) -> Result<Self> {
        let text = fs::read_to_string(file)
            .with_context(|| format!("cannot read template {}", file.display()))?;
        let template: Template = serde_json::from_str(&text)
            .with_context(|| format!("{} is not a valid template", file.display()))?;
        template
            .validate()
            .with_context(|| format!("{} is not a valid template", file.display()))?;
        Ok(template)
    }

    fn validate(&self) -> Result<()> {
        for (kind, text) in &self.motions {
            check(&kind_name(*kind), text, placeholders(*kind))?;
        }
        if let Some(marker) = &self.marker {
            check("marker", marker, &[CODE])?;
        }
        Ok(())
    }

    fn number(&self, value: Option<f64>) -> String {
        value.map_or_else(String::new, |value| number(value, self.decimals))
    }

    fn write(&self, motion: &NewMotion) -> Option<String> {
        let template = self.motions.get(&motion.kind)?;
        let side = match motion.side.unwrap_or(DriveSide::Left) {
            DriveSide::Left => LEFT,
            DriveSide::Right => RIGHT,
        };
        let asynchronous = if motion.asynchronous { TRUE } else { FALSE };
        Some(fill(
            template,
            &[
                (X, self.number(motion.x)),
                (Y, self.number(motion.y)),
                (HEADING, self.number(motion.heading)),
                (ANGLE, self.number(motion.heading)),
                (DISTANCE, self.number(motion.distance)),
                (SIDE, side.to_owned()),
                (ASYNC, asynchronous.to_owned()),
            ],
        ))
    }

    fn marker(&self, code: &str) -> String {
        self.marker.as_ref().map_or_else(
            || code.to_owned(),
            |marker| fill(marker, &[(CODE, code.to_owned())]),
        )
    }
}

pub enum Output {
    Dialect(&'static Dialect),
    Template(Box<Template>),
}

impl Output {
    pub fn resolve(to: &str, base: &Path) -> Result<Self> {
        if let Some(dialect) = dialect::named(to) {
            return Ok(Self::Dialect(dialect));
        }
        if !to.to_ascii_lowercase().ends_with(TEMPLATE_SUFFIX) {
            bail!(
                "{to} is not a library ({}) or a {TEMPLATE_SUFFIX} file",
                dialect::DIALECTS
                    .iter()
                    .map(|dialect| dialect.name)
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        Template::read(&base.join(to)).map(|template| Self::Template(Box::new(template)))
    }

    fn supports(&self, motion: &NewMotion) -> bool {
        match self {
            Self::Dialect(dialect) => dialect.function(motion.kind, motion.asynchronous).is_some(),
            Self::Template(template) => template.motions.contains_key(&motion.kind),
        }
    }

    fn write(&self, motion: &NewMotion, segment: &Segment) -> Option<String> {
        match self {
            Self::Dialect(dialect) => motion
                .statements(dialect, &segment.receiver, &segment.access)
                .ok()
                .map(|statements| statements.join(LINE_BREAK)),
            Self::Template(template) => template.write(motion),
        }
    }

    fn marker(&self, code: &str) -> String {
        match self {
            Self::Dialect(_) => code.to_owned(),
            Self::Template(template) => template.marker(code),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Exported {
    pub code: String,
    pub unconverted: Vec<usize>,
}

#[derive(Debug, Clone, Copy, Default)]
struct Tracked {
    position: Option<(f64, f64)>,
    heading: Option<f64>,
}

fn bound(heading: f64) -> f64 {
    heading.rem_euclid(FULL_TURN)
}

fn wrap(angle: f64) -> f64 {
    (angle + HALF_TURN).rem_euclid(FULL_TURN) - HALF_TURN
}

fn heading_between(from: (f64, f64), to: (f64, f64)) -> Option<f64> {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    (dx != 0.0 || dy != 0.0).then(|| bound(dx.atan2(dy).to_degrees()))
}

fn advance(from: (f64, f64), heading: f64, distance: f64) -> (f64, f64) {
    let radians = heading.to_radians();
    (
        from.0 + radians.sin() * distance,
        from.1 + radians.cos() * distance,
    )
}

fn motion(segment: &Segment) -> Option<NewMotion> {
    let mut motion = NewMotion {
        kind: segment.kind,
        asynchronous: segment.asynchronous,
        x: None,
        y: None,
        heading: None,
        distance: None,
        side: segment.side,
    };
    match segment.target.as_ref()? {
        Target::Point { x, y } => {
            motion.x = Some(x.inches);
            motion.y = Some(y.inches);
        }
        Target::Pose { x, y, heading } => {
            motion.x = Some(x.inches);
            motion.y = Some(y.inches);
            motion.heading = Some(heading.degrees);
            if motion.kind == MotionKind::MoveToPoint {
                motion.kind = MotionKind::MoveToPose;
            }
        }
        Target::Angle { angle } => motion.heading = Some(angle.degrees),
        Target::Distance { distance } => motion.distance = Some(distance.inches),
    }
    Some(motion)
}

fn point(motion: &NewMotion) -> Option<(f64, f64)> {
    Some((motion.x?, motion.y?))
}

fn alternative(motion: &NewMotion, tracked: Tracked) -> Option<NewMotion> {
    let with = |kind: MotionKind| NewMotion { kind, ..*motion };
    match motion.kind {
        MotionKind::TurnBy | MotionKind::SwingBy => {
            let kind = if motion.kind == MotionKind::TurnBy {
                MotionKind::TurnToAngle
            } else {
                MotionKind::SwingToAngle
            };
            Some(NewMotion {
                heading: Some(bound(tracked.heading? + motion.heading?)),
                ..with(kind)
            })
        }
        MotionKind::TurnToAngle | MotionKind::SwingToAngle => {
            let kind = if motion.kind == MotionKind::TurnToAngle {
                MotionKind::TurnBy
            } else {
                MotionKind::SwingBy
            };
            Some(NewMotion {
                heading: Some(wrap(motion.heading? - tracked.heading?)),
                ..with(kind)
            })
        }
        MotionKind::TurnToPoint | MotionKind::SwingToPoint => {
            let kind = if motion.kind == MotionKind::TurnToPoint {
                MotionKind::TurnToAngle
            } else {
                MotionKind::SwingToAngle
            };
            Some(NewMotion {
                x: None,
                y: None,
                heading: Some(heading_between(tracked.position?, point(motion)?)?),
                ..with(kind)
            })
        }
        MotionKind::DriveBy => {
            let distance = motion.distance.filter(|distance| *distance >= 0.0)?;
            let (x, y) = advance(tracked.position?, tracked.heading?, distance);
            Some(NewMotion {
                x: Some(x),
                y: Some(y),
                distance: None,
                ..with(MotionKind::MoveToPoint)
            })
        }
        MotionKind::SetPose | MotionKind::MoveToPoint | MotionKind::MoveToPose => None,
    }
}

fn follow(motion: Option<&NewMotion>, tracked: Tracked) -> Tracked {
    let Some(motion) = motion else {
        return Tracked::default();
    };
    let target = point(motion);
    match motion.kind {
        MotionKind::SetPose | MotionKind::MoveToPose => Tracked {
            position: target,
            heading: motion.heading,
        },
        MotionKind::MoveToPoint => Tracked {
            position: target,
            heading: tracked
                .position
                .zip(target)
                .and_then(|(from, to)| heading_between(from, to))
                .or(tracked.heading),
        },
        MotionKind::TurnToAngle => Tracked {
            heading: motion.heading,
            ..tracked
        },
        MotionKind::TurnToPoint => Tracked {
            heading: tracked
                .position
                .zip(target)
                .and_then(|(from, to)| heading_between(from, to)),
            ..tracked
        },
        MotionKind::TurnBy => Tracked {
            heading: tracked
                .heading
                .zip(motion.heading)
                .map(|(heading, angle)| bound(heading + angle)),
            ..tracked
        },
        MotionKind::SwingToAngle | MotionKind::SwingToPoint | MotionKind::SwingBy => Tracked {
            position: None,
            heading: follow(
                Some(&NewMotion {
                    kind: match motion.kind {
                        MotionKind::SwingToAngle => MotionKind::TurnToAngle,
                        MotionKind::SwingToPoint => MotionKind::TurnToPoint,
                        _ => MotionKind::TurnBy,
                    },
                    ..*motion
                }),
                tracked,
            )
            .heading,
        },
        MotionKind::DriveBy => Tracked {
            position: tracked
                .position
                .zip(tracked.heading)
                .zip(motion.distance)
                .map(|((from, heading), distance)| advance(from, heading, distance)),
            ..tracked
        },
    }
}

fn original(source: &str, segment: &Segment) -> String {
    let text = |range: TextRange| source.get(range.start..range.end).unwrap_or_default();
    match segment.wait {
        Some(wait) => format!("{}{LINE_BREAK}{}", text(segment.statement), text(wait)),
        None => text(segment.statement).to_owned(),
    }
}

fn convert(
    output: &Output,
    motion: &NewMotion,
    segment: &Segment,
    tracked: Tracked,
) -> Option<String> {
    if output.supports(motion) {
        return output.write(motion, segment);
    }
    let alternative = alternative(motion, tracked)?;
    if output.supports(&alternative) {
        output.write(&alternative, segment)
    } else {
        None
    }
}

pub fn export(source: &str, route: &Route, output: &Output) -> Exported {
    let mut lines = Vec::new();
    let mut unconverted = Vec::new();
    let mut tracked = Tracked::default();
    let mut index = 0;
    let mut copied: Option<TextRange> = None;
    for item in &route.items {
        match item {
            Item::Marker(marker) => {
                copied = None;
                lines.push(output.marker(&marker.text));
            }
            Item::Segment(segment) => {
                let motion = if segment.editable {
                    motion(segment)
                } else {
                    None
                };
                let written = motion
                    .as_ref()
                    .and_then(|motion| convert(output, motion, segment, tracked));
                if let Some(text) = written {
                    copied = None;
                    lines.push(text);
                } else {
                    if copied != Some(segment.statement) {
                        lines.push(original(source, segment));
                    }
                    copied = Some(segment.statement);
                    unconverted.push(index);
                }
                tracked = follow(motion.as_ref(), tracked);
                index += 1;
            }
        }
    }
    lines.retain(|line| !line.is_empty());
    Exported {
        code: lines.join(LINE_BREAK),
        unconverted,
    }
}
