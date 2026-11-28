/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::f64::consts::PI;

use crate::model::{Angle, Length};

const INCHES_PER_FOOT: f64 = 12.0;
const INCHES_PER_TILE: f64 = 24.0;
const INCHES_PER_METER: f64 = 1.0 / 0.0254;
const INCHES_PER_CENTIMETER: f64 = 1.0 / 2.54;
const INCHES_PER_MILLIMETER: f64 = 1.0 / 25.4;
const DEGREES_PER_RADIAN: f64 = 180.0 / PI;
const DEGREES_PER_REVOLUTION: f64 = 360.0;

const LENGTH_UNITS: &[(&str, f64)] = &[
    ("in", 1.0),
    ("ft", INCHES_PER_FOOT),
    ("tiles", INCHES_PER_TILE),
    ("m", INCHES_PER_METER),
    ("cm", INCHES_PER_CENTIMETER),
    ("mm", INCHES_PER_MILLIMETER),
];

const ANGLE_UNITS: &[(&str, f64)] = &[
    ("deg", 1.0),
    ("rad", DEGREES_PER_RADIAN),
    ("rev", DEGREES_PER_REVOLUTION),
];

fn lookup(units: &'static [(&'static str, f64)], suffix: &str) -> Option<(&'static str, f64)> {
    let name = suffix.strip_prefix('_')?;
    units
        .iter()
        .find(|(unit, _)| *unit == name)
        .map(|(unit, factor)| (*unit, *factor))
}

pub fn length(value: f64, suffix: &str) -> Option<Length> {
    lookup(LENGTH_UNITS, suffix).map(|(unit, factor)| Length {
        inches: value * factor,
        unit,
    })
}

pub fn angle(value: f64, suffix: &str) -> Option<Angle> {
    lookup(ANGLE_UNITS, suffix).map(|(unit, factor)| Angle {
        degrees: value * factor,
        unit,
    })
}
