/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use crate::model::MotionKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Argument {
    Point,
    PointOrPose,
    Pose,
    Angle,
    Side,
    Settings,
}

#[derive(Debug, Clone, Copy)]
pub struct Call {
    pub function: &'static str,
    pub kind: MotionKind,
    pub asynchronous: bool,
    pub arguments: &'static [Argument],
}

#[derive(Debug, Clone, Copy)]
pub struct Dialect {
    pub name: &'static str,
    pub calls: &'static [Call],
}

impl Dialect {
    pub fn call(&self, function: &str) -> Option<&Call> {
        self.calls.iter().find(|call| call.function == function)
    }

    pub fn function(&self, kind: MotionKind, asynchronous: bool) -> Option<&Call> {
        let kind = match kind {
            MotionKind::MoveToPose => MotionKind::MoveToPoint,
            other => other,
        };
        self.calls
            .iter()
            .find(|call| call.kind == kind && call.asynchronous == asynchronous)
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

use Argument::{Angle, Point, PointOrPose, Pose, Settings, Side};
use MotionKind::{
    MoveToPoint, SetPose, SwingBy, SwingToAngle, SwingToPoint, TurnBy, TurnToAngle, TurnToPoint,
};

const SET_POSE: &[Argument] = &[Pose];
const MOVE: &[Argument] = &[PointOrPose, Settings];
const TURN_ANGLE: &[Argument] = &[Angle, Settings];
const TURN_POINT: &[Argument] = &[Point, Settings];
const SWING_ANGLE: &[Argument] = &[Angle, Side, Settings];
const SWING_POINT: &[Argument] = &[Point, Side, Settings];

pub const BROMINE: Dialect = Dialect {
    name: "bromine",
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
};
