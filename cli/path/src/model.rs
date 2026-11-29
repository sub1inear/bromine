/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextRange {
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub column: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Length {
    pub inches: f64,
    pub range: TextRange,
    pub unit: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Angle {
    pub degrees: f64,
    pub range: TextRange,
    pub unit: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MotionKind {
    SetPose,
    MoveToPoint,
    MoveToPose,
    TurnToAngle,
    TurnToPoint,
    TurnBy,
    SwingToAngle,
    SwingToPoint,
    SwingBy,
    DriveBy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DriveSide {
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Target {
    Point {
        x: Length,
        y: Length,
    },
    Pose {
        x: Length,
        y: Length,
        heading: Angle,
    },
    Angle {
        angle: Angle,
    },
    Distance {
        distance: Length,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub kind: MotionKind,
    pub function: String,
    pub receiver: String,
    pub access: String,
    pub asynchronous: bool,
    pub editable: bool,
    pub target: Option<Target>,
    pub side: Option<DriveSide>,
    pub settings: Option<String>,
    pub statement: TextRange,
    pub wait: Option<TextRange>,
    pub range: TextRange,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Marker {
    pub text: String,
    pub delay: Option<f64>,
    pub range: TextRange,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Item {
    Segment(Box<Segment>),
    Marker(Marker),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Route {
    pub name: String,
    pub file: PathBuf,
    pub range: TextRange,
    pub items: Vec<Item>,
}

impl Route {
    pub fn segments(&self) -> impl Iterator<Item = &Segment> {
        self.items.iter().filter_map(|item| match item {
            Item::Segment(segment) => Some(segment.as_ref()),
            Item::Marker(_) => None,
        })
    }
}
