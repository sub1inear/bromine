/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::path::Path;

use bromine_project::Project;

use crate::model::MotionKind;
use crate::units::{BROMINE_UNITS, OKAPI_UNITS, PLAIN_UNITS, Units};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Argument {
    X,
    Y,
    Heading,
    Angle,
    Distance,
    Point,
    Pose,
    PointOrPose,
    Odom(&'static str),
    Side,
    Settings,
    Async,
    Fixed(&'static str),
    Rest,
}

#[derive(Debug, Clone, Copy)]
pub struct Call {
    pub function: &'static str,
    pub kind: MotionKind,
    pub asynchronous: bool,
    pub arguments: &'static [Argument],
}

impl Call {
    fn accepts_pose(&self) -> bool {
        self.arguments
            .iter()
            .any(|argument| matches!(argument, Argument::PointOrPose | Argument::Odom(_)))
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Sides {
    pub left: &'static str,
    pub right: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub struct Dialect {
    pub name: &'static str,
    pub label: &'static str,
    pub template: &'static str,
    pub headers: &'static str,
    pub calls: &'static [Call],
    pub units: Units,
    pub sides: Sides,
    pub waits: &'static [&'static str],
    pub wait: Option<&'static str>,
}

impl Dialect {
    pub fn candidates<'a>(&'a self, function: &'a str) -> impl Iterator<Item = &'a Call> + 'a {
        self.calls
            .iter()
            .filter(move |call| call.function == function)
    }

    pub fn is_wait(&self, function: &str) -> bool {
        self.waits.contains(&function)
    }

    fn pick(&self, asynchronous: bool, accepts: impl Fn(&Call) -> bool) -> Option<&Call> {
        let matching: Vec<&Call> = self.calls.iter().filter(|call| accepts(call)).collect();
        matching
            .iter()
            .find(|call| call.asynchronous == asynchronous)
            .or(matching.first())
            .copied()
    }

    pub fn function(&self, kind: MotionKind, asynchronous: bool) -> Option<&Call> {
        self.pick(asynchronous, |call| call.kind == kind)
            .or_else(|| match kind {
                MotionKind::MoveToPose => self.pick(asynchronous, |call| {
                    call.kind == MotionKind::MoveToPoint && call.accepts_pose()
                }),
                _ => None,
            })
    }
}

const fn call(
    function: &'static str,
    kind: MotionKind,
    asynchronous: bool,
    arguments: &'static [Argument],
) -> Call {
    Call {
        function,
        kind,
        asynchronous,
        arguments,
    }
}

use Argument::{
    Angle, Async, Distance, Fixed, Heading, Odom, Point, PointOrPose, Pose, Rest, Settings, Side,
    X, Y,
};
use MotionKind::{
    DriveBy, MoveToPoint, MoveToPose, SetPose, SwingBy, SwingToAngle, SwingToPoint, TurnBy,
    TurnToAngle, TurnToPoint,
};

const SET_POSE: &[Argument] = &[Pose];
const MOVE: &[Argument] = &[PointOrPose, Settings];
const TURN_ANGLE: &[Argument] = &[Angle, Settings];
const TURN_POINT: &[Argument] = &[Point, Settings];
const SWING_ANGLE: &[Argument] = &[Angle, Side, Settings];
const SWING_POINT: &[Argument] = &[Point, Side, Settings];

pub const BROMINE: Dialect = Dialect {
    name: "bromine",
    label: "Bromine Lib",
    template: "bromine-lib",
    headers: "bromine-lib",
    calls: &[
        call("setPose", SetPose, false, SET_POSE),
        call("moveTo", MoveToPoint, false, MOVE),
        call("moveToAsync", MoveToPoint, true, MOVE),
        call("turnToAngle", TurnToAngle, false, TURN_ANGLE),
        call("turnToAngleAsync", TurnToAngle, true, TURN_ANGLE),
        call("turnToPoint", TurnToPoint, false, TURN_POINT),
        call("turnToPointAsync", TurnToPoint, true, TURN_POINT),
        call("turnBy", TurnBy, false, TURN_ANGLE),
        call("turnByAsync", TurnBy, true, TURN_ANGLE),
        call("swingToAngle", SwingToAngle, false, SWING_ANGLE),
        call("swingToAngleAsync", SwingToAngle, true, SWING_ANGLE),
        call("swingToPoint", SwingToPoint, false, SWING_POINT),
        call("swingToPointAsync", SwingToPoint, true, SWING_POINT),
        call("swingBy", SwingBy, false, SWING_ANGLE),
        call("swingByAsync", SwingBy, true, SWING_ANGLE),
    ],
    units: BROMINE_UNITS,
    sides: Sides {
        left: "DriveSide::Left",
        right: "DriveSide::Right",
    },
    waits: &[],
    wait: None,
};

const LEMLIB_TIMEOUT_MS: &str = "2000";
const LEMLIB_TIMEOUT: Argument = Fixed(LEMLIB_TIMEOUT_MS);

pub const LEMLIB: Dialect = Dialect {
    name: "lemlib",
    label: "LemLib",
    template: "LemLib",
    headers: "lemlib",
    calls: &[
        call("setPose", SetPose, false, &[X, Y, Heading]),
        call("setPose", SetPose, false, &[Pose]),
        call(
            "moveToPoint",
            MoveToPoint,
            true,
            &[X, Y, LEMLIB_TIMEOUT, Settings, Async],
        ),
        call(
            "moveToPose",
            MoveToPose,
            true,
            &[X, Y, Heading, LEMLIB_TIMEOUT, Settings, Async],
        ),
        call(
            "turnToHeading",
            TurnToAngle,
            true,
            &[Angle, LEMLIB_TIMEOUT, Settings, Async],
        ),
        call(
            "turnToPoint",
            TurnToPoint,
            true,
            &[X, Y, LEMLIB_TIMEOUT, Settings, Async],
        ),
        call(
            "swingToHeading",
            SwingToAngle,
            true,
            &[Angle, Side, LEMLIB_TIMEOUT, Settings, Async],
        ),
        call(
            "swingToPoint",
            SwingToPoint,
            true,
            &[X, Y, Side, LEMLIB_TIMEOUT, Settings, Async],
        ),
    ],
    units: PLAIN_UNITS,
    sides: Sides {
        left: "lemlib::DriveSide::LEFT",
        right: "lemlib::DriveSide::RIGHT",
    },
    waits: &["waitUntilDone"],
    wait: None,
};

const EZ_DRIVE_SPEED: Argument = Fixed("110");
const EZ_TURN_SPEED: Argument = Fixed("90");
const EZ_SWING_SPEED: Argument = Fixed("110");
const EZ_FORWARD: Argument = Fixed("fwd");
const EZ_ODOM: Argument = Odom("fwd, 110");

pub const EZ_TEMPLATE: Dialect = Dialect {
    name: "ez",
    label: "EZ-Template",
    template: "EZ-Template",
    headers: "EZ-Template",
    calls: &[
        call("odom_xyt_set", SetPose, false, &[X, Y, Heading]),
        call("odom_pose_set", SetPose, false, &[Pose]),
        call(
            "pid_drive_set",
            DriveBy,
            true,
            &[Distance, EZ_DRIVE_SPEED, Rest],
        ),
        call("pid_odom_set", MoveToPoint, true, &[EZ_ODOM, Rest]),
        call(
            "pid_odom_set",
            DriveBy,
            true,
            &[Distance, EZ_DRIVE_SPEED, Rest],
        ),
        call(
            "pid_turn_set",
            TurnToAngle,
            true,
            &[Angle, EZ_TURN_SPEED, Rest],
        ),
        call(
            "pid_turn_set",
            TurnToPoint,
            true,
            &[Point, EZ_FORWARD, EZ_TURN_SPEED, Rest],
        ),
        call(
            "pid_turn_relative_set",
            TurnBy,
            true,
            &[Angle, EZ_TURN_SPEED, Rest],
        ),
        call(
            "pid_swing_set",
            SwingToAngle,
            true,
            &[Side, Angle, EZ_SWING_SPEED, Rest],
        ),
        call(
            "pid_swing_relative_set",
            SwingBy,
            true,
            &[Side, Angle, EZ_SWING_SPEED, Rest],
        ),
    ],
    units: OKAPI_UNITS,
    sides: Sides {
        left: "ez::RIGHT_SWING",
        right: "ez::LEFT_SWING",
    },
    waits: &["pid_wait", "pid_wait_quick", "pid_wait_quick_chain"],
    wait: Some("pid_wait"),
};

const INCLUDE_DIR: &str = "include";

pub const DIALECTS: &[&Dialect] = &[&BROMINE, &LEMLIB, &EZ_TEMPLATE];

pub fn named(name: &str) -> Option<&'static Dialect> {
    DIALECTS
        .iter()
        .copied()
        .find(|dialect| dialect.name == name)
}

pub fn detect(start: &Path) -> &'static Dialect {
    match Project::open(start) {
        Ok(project) => for_project(
            |name| project.template(name).is_some(),
            |headers| project.directory().join(INCLUDE_DIR).join(headers).is_dir(),
        ),
        Err(_) => &BROMINE,
    }
}

pub fn for_project(
    installed: impl Fn(&str) -> bool,
    has_headers: impl Fn(&str) -> bool,
) -> &'static Dialect {
    DIALECTS
        .iter()
        .copied()
        .find(|dialect| installed(dialect.template))
        .or_else(|| {
            DIALECTS
                .iter()
                .copied()
                .find(|dialect| has_headers(dialect.headers))
        })
        .unwrap_or(&BROMINE)
}
