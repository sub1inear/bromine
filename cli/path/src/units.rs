/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::f64::consts::PI;

use crate::model::{Angle, Length, TextRange};

const INCHES_PER_FOOT: f64 = 12.0;
const INCHES_PER_TILE: f64 = 24.0;
const INCHES_PER_METER: f64 = 1.0 / 0.0254;
pub(crate) const INCHES_PER_CENTIMETER: f64 = 1.0 / 2.54;
const INCHES_PER_MILLIMETER: f64 = 1.0 / 25.4;
const DEGREES_PER_RADIAN: f64 = 180.0 / PI;
const DEGREES_PER_REVOLUTION: f64 = 360.0;
pub(crate) const LITERAL_DECIMALS: usize = 3;
const NEGATIVE_ZERO: &str = "-0";
const ZERO: &str = "0";
const SUFFIX_PREFIX: char = '_';
const SECONDS_PER_MILLISECOND: f64 = 0.001;
const SECONDS_PER_MINUTE: f64 = 60.0;
const TIMES: &[(&str, f64)] = &[
    ("s", 1.0),
    ("ms", SECONDS_PER_MILLISECOND),
    ("min", SECONDS_PER_MINUTE),
];

pub(crate) fn delay_seconds(value: f64, suffix: Option<&str>) -> Option<f64> {
    let factor = match suffix {
        None => SECONDS_PER_MILLISECOND,
        Some(suffix) => lookup(TIMES, false, Some(suffix))?.1,
    };
    (value >= 0.0).then_some(value * factor)
}
pub const PLAIN: &str = "";

#[derive(Debug, Clone, Copy)]
pub struct Units {
    pub lengths: &'static [(&'static str, f64)],
    pub angles: &'static [(&'static str, f64)],
    pub plain: bool,
    pub length: &'static str,
    pub angle: &'static str,
}

pub const BROMINE_UNITS: Units = Units {
    lengths: &[
        ("in", 1.0),
        ("ft", INCHES_PER_FOOT),
        ("tiles", INCHES_PER_TILE),
        ("m", INCHES_PER_METER),
        ("cm", INCHES_PER_CENTIMETER),
        ("mm", INCHES_PER_MILLIMETER),
    ],
    angles: &[
        ("deg", 1.0),
        ("rad", DEGREES_PER_RADIAN),
        ("rev", DEGREES_PER_REVOLUTION),
    ],
    plain: false,
    length: "in",
    angle: "deg",
};

pub const OKAPI_UNITS: Units = Units {
    lengths: &[
        ("in", 1.0),
        ("ft", INCHES_PER_FOOT),
        ("tile", INCHES_PER_TILE),
        ("m", INCHES_PER_METER),
        ("cm", INCHES_PER_CENTIMETER),
        ("mm", INCHES_PER_MILLIMETER),
    ],
    angles: &[("deg", 1.0), ("rad", DEGREES_PER_RADIAN)],
    plain: true,
    length: "in",
    angle: "deg",
};

pub const PLAIN_UNITS: Units = Units {
    lengths: &[],
    angles: &[],
    plain: true,
    length: PLAIN,
    angle: PLAIN,
};

fn lookup(
    units: &'static [(&'static str, f64)],
    plain: bool,
    suffix: Option<&str>,
) -> Option<(&'static str, f64)> {
    let Some(suffix) = suffix else {
        return plain.then_some((PLAIN, 1.0));
    };
    let name = suffix.strip_prefix(SUFFIX_PREFIX)?;
    units
        .iter()
        .find(|(unit, _)| *unit == name)
        .map(|(unit, factor)| (*unit, *factor))
}

fn factor(units: &[(&str, f64)], unit: &str) -> f64 {
    units
        .iter()
        .find(|(known, _)| *known == unit)
        .map_or(1.0, |(_, factor)| *factor)
}

pub(crate) fn number(value: f64, decimals: usize) -> String {
    let text = format!("{value:.decimals$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        &text
    };
    if text == NEGATIVE_ZERO {
        ZERO.to_owned()
    } else {
        text.to_owned()
    }
}

fn literal(value: f64, unit: &str) -> String {
    let text = number(value, LITERAL_DECIMALS);
    if unit.is_empty() {
        text.to_owned()
    } else {
        format!("{text}{SUFFIX_PREFIX}{unit}")
    }
}

impl Units {
    pub fn length(&self, value: f64, suffix: Option<&str>, range: TextRange) -> Option<Length> {
        lookup(self.lengths, self.plain, suffix).map(|(unit, factor)| Length {
            inches: value * factor,
            unit,
            range,
        })
    }

    pub fn angle(&self, value: f64, suffix: Option<&str>, range: TextRange) -> Option<Angle> {
        lookup(self.angles, self.plain, suffix).map(|(unit, factor)| Angle {
            degrees: value * factor,
            unit,
            range,
        })
    }

    pub fn length_literal(&self, inches: f64, unit: &str) -> String {
        literal(inches / factor(self.lengths, unit), unit)
    }

    pub fn angle_literal(&self, degrees: f64, unit: &str) -> String {
        literal(degrees / factor(self.angles, unit), unit)
    }
}
