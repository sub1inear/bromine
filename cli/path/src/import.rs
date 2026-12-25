/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use crate::dialect::Dialect;
use crate::edit::{self, NewMotion, TextEdit};
use crate::model::{Item, MotionKind, Route, Target};
use crate::parse;
use crate::units::INCHES_PER_CENTIMETER;

const DATA_MARKER: &str = "#PATH.JERRYIO-DATA";
const END_POINT: &str = "end-point";
const LEGACY_VERSION_PREFIX: &str = "0.1.";
const LEGACY_UNITS: [(u32, f64); 5] = [(1, 0.1), (2, 1.0), (3, 100.0), (4, 2.54), (5, 30.48)];
const LINEAR_CONTROLS: usize = 2;
const CUBIC_CONTROLS: usize = 4;
const SAME_POSITION_INCHES: f64 = 1e-6;
const FULL_TURN_DEGREES: f64 = 360.0;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PathFile {
    #[serde(default)]
    app_version: String,
    gc: GeneralConfig,
    paths: Vec<FilePath>,
}

#[derive(Debug, Deserialize)]
struct GeneralConfig {
    uol: f64,
}

#[derive(Debug, Deserialize)]
struct FilePath {
    #[serde(default)]
    name: String,
    segments: Vec<FileSegment>,
}

#[derive(Debug, Deserialize)]
struct FileSegment {
    controls: Vec<Control>,
}

#[derive(Debug, Deserialize)]
struct Control {
    x: f64,
    y: f64,
    #[serde(default)]
    heading: f64,
    #[serde(rename = "__type", default)]
    kind: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Pose {
    x: f64,
    y: f64,
    heading: f64,
}

impl Pose {
    fn same_position(self, other: Pose) -> bool {
        (self.x - other.x).hypot(self.y - other.y) < SAME_POSITION_INCHES
    }
}

fn centimeters_per_unit(file: &PathFile) -> Result<f64> {
    let uol = file.gc.uol;
    let centimeters = if file.app_version.starts_with(LEGACY_VERSION_PREFIX) {
        LEGACY_UNITS
            .iter()
            .find(|(code, _)| f64::from(*code) == uol)
            .map(|(_, centimeters)| *centimeters)
            .with_context(|| format!("unknown unit of length {uol}"))?
    } else {
        uol
    };
    if !(centimeters.is_finite() && centimeters > 0.0) {
        bail!("unknown unit of length {uol}");
    }
    Ok(centimeters)
}

fn read(data: &str) -> Result<PathFile> {
    let line = data
        .lines()
        .find(|line| line.starts_with(DATA_MARKER))
        .with_context(|| format!("the file has no {DATA_MARKER} line"))?;
    serde_json::from_str(line[DATA_MARKER.len()..].trim())
        .with_context(|| format!("the {DATA_MARKER} line is not valid path data"))
}

fn end_pose(control: &Control, scale: f64) -> Result<Pose> {
    if control.kind != END_POINT {
        bail!("a segment does not start and end on an end point");
    }
    if !(control.x.is_finite() && control.y.is_finite() && control.heading.is_finite()) {
        bail!("a point has a coordinate that is not a number");
    }
    Ok(Pose {
        x: control.x * scale,
        y: control.y * scale,
        heading: control.heading.rem_euclid(FULL_TURN_DEGREES),
    })
}

fn motion(kind: MotionKind, pose: Pose) -> NewMotion {
    NewMotion {
        kind,
        asynchronous: false,
        x: Some(pose.x),
        y: Some(pose.y),
        heading: (kind != MotionKind::MoveToPoint).then_some(pose.heading),
        distance: None,
        side: None,
    }
}

fn chosen<'file>(file: &'file PathFile, path: Option<&str>) -> Result<Vec<&'file FilePath>> {
    let paths: Vec<&FilePath> = match path {
        Some(name) => file.paths.iter().filter(|path| path.name == name).collect(),
        None => file.paths.iter().collect(),
    };
    match (paths.is_empty(), path) {
        (true, Some(name)) => bail!(
            "the file has no path named {name:?}; it has {}",
            file.paths
                .iter()
                .map(|path| format!("{:?}", path.name))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        (true, None) => bail!("the file has no paths"),
        _ => Ok(paths),
    }
}

fn poses(data: &str, path: Option<&str>) -> Result<(Pose, Vec<NewMotion>)> {
    let file = read(data)?;
    let scale = centimeters_per_unit(&file)? * INCHES_PER_CENTIMETER;
    let mut start = None;
    let mut last: Option<Pose> = None;
    let mut motions = Vec::new();
    for path in chosen(&file, path)? {
        for segment in &path.segments {
            let kind = match segment.controls.len() {
                LINEAR_CONTROLS => MotionKind::MoveToPoint,
                CUBIC_CONTROLS => MotionKind::MoveToPose,
                count => bail!("a segment has {count} control points"),
            };
            let (Some(first), Some(end)) = (segment.controls.first(), segment.controls.last())
            else {
                continue;
            };
            let first = end_pose(first, scale)?;
            let end = end_pose(end, scale)?;
            match last {
                None => start = Some(first),
                Some(previous) if !previous.same_position(first) => {
                    motions.push(motion(MotionKind::MoveToPoint, first));
                }
                Some(_) => {}
            }
            motions.push(motion(kind, end));
            last = Some(end);
        }
    }
    let start = start.context("the chosen paths have no segments")?;
    Ok((start, motions))
}

pub fn import(
    source: &str,
    dialect: &Dialect,
    route: &Route,
    data: &str,
    path: Option<&str>,
) -> Result<Vec<TextEdit>> {
    let (start, mut motions) = poses(data, path)?;
    let mut edits = Vec::new();
    let only_start = route
        .segments()
        .all(|segment| segment.kind == MotionKind::SetPose);
    let start_pose = route
        .segments()
        .enumerate()
        .last()
        .filter(|(_, segment)| {
            only_start && segment.editable && matches!(segment.target, Some(Target::Pose { .. }))
        })
        .map(|(index, _)| index);
    match start_pose {
        Some(index) => {
            for change in [
                edit::Edit::MoveWaypoint {
                    segment: index,
                    x: start.x,
                    y: start.y,
                },
                edit::Edit::SetHeading {
                    segment: index,
                    heading: start.heading,
                },
            ] {
                edits.extend(edit::edit(source, dialect, route, &change)?);
            }
        }
        None => motions.insert(0, motion(MotionKind::MoveToPoint, start)),
    }
    let last = route.items.last().context("the route has no statements")?;
    let (anchor, end) = match last {
        Item::Segment(segment) => (
            segment.statement.start,
            segment.wait.unwrap_or(segment.statement).end,
        ),
        Item::Marker(marker) => (marker.range.start, marker.range.end),
    };
    let (receiver, access) = route
        .segments()
        .next()
        .map(|segment| (segment.receiver.as_str(), segment.access.as_str()))
        .context("the route has no segments")?;
    let indent = parse::line_indent(source, anchor);
    let line_break = edit::line_break(source);
    let mut text = String::new();
    for motion in &mut motions {
        if dialect.function(motion.kind, motion.asynchronous).is_none() {
            motion.kind = MotionKind::MoveToPoint;
            motion.heading = None;
        }
        for line in motion.statements(dialect, receiver, access)? {
            text.push_str(line_break);
            text.push_str(indent);
            text.push_str(&line);
        }
    }
    let end = edit::insertion_point(source, end);
    edits.push(edit::text_edit(source, end, end, text));
    Ok(edits)
}
