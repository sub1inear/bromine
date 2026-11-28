export type LengthUnit = "in" | "cm" | "mm";
export type AngleUnit = "deg" | "rad";

export interface Units {
  readonly length: LengthUnit;
  readonly angle: AngleUnit;
}

export const DEFAULT_UNITS: Units = { length: "in", angle: "deg" };

const CM_PER_INCH = 2.54;
const MM_PER_INCH = 25.4;
const DEGREES_PER_HALF_TURN = 180;
const LENGTH_DIGITS = 1;
const ANGLE_DIGITS: Readonly<Record<AngleUnit, number>> = { deg: 1, rad: 3 };

const INCHES_TO: Readonly<Record<LengthUnit, number>> = {
  in: 1,
  cm: CM_PER_INCH,
  mm: MM_PER_INCH,
};

export function toRadians(degrees: number): number {
  return (degrees * Math.PI) / DEGREES_PER_HALF_TURN;
}

export function toDegrees(radians: number): number {
  return (radians * DEGREES_PER_HALF_TURN) / Math.PI;
}

export function formatLength(inches: number, unit: LengthUnit): string {
  return `${(inches * INCHES_TO[unit]).toFixed(LENGTH_DIGITS)} ${unit}`;
}

export function formatAngle(degrees: number, unit: AngleUnit): string {
  const value = unit === "deg" ? degrees : toRadians(degrees);
  const suffix = unit === "deg" ? "°" : " rad";
  return `${value.toFixed(ANGLE_DIGITS[unit])}${suffix}`;
}
