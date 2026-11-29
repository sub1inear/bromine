import type { Pose } from "../shared/field/description";
import { DEFAULT_UNITS, formatAngle, formatLength } from "../shared/units";
import type { Topic, TopicValue } from "./model";

const TIME_DIGITS = 3;
const SMALL_DIGITS = 4;
const LARGE_DIGITS = 2;
const LARGE_VALUE = 100;
const TICK_STEPS = [1, 2, 5] as const;
const DECADE = 10;
const ZERO_FRACTION = 1e-9;

export const SERIES_COLORS = [
  "charts-blue",
  "charts-orange",
  "charts-green",
  "charts-purple",
  "charts-red",
  "charts-yellow",
] as const;

export function seriesColor(index: number): string {
  return SERIES_COLORS[index % SERIES_COLORS.length] ?? "charts-blue";
}

export function formatTime(seconds: number): string {
  return `${seconds.toFixed(TIME_DIGITS)} s`;
}

export function formatNumber(value: number): string {
  if (!Number.isFinite(value)) {
    return String(value);
  }
  if (Number.isInteger(value)) {
    return String(value);
  }
  return String(
    Number(value.toFixed(Math.abs(value) >= LARGE_VALUE ? LARGE_DIGITS : SMALL_DIGITS)),
  );
}

export function withUnit(text: string, unit: string | null): string {
  return unit === null || unit === "" ? text : `${text} ${unit}`;
}

export function formatPose(pose: Pose): string {
  const { length, angle } = DEFAULT_UNITS;
  return `(${formatLength(pose.x, length)}, ${formatLength(pose.y, length)}, ${formatAngle(pose.heading, angle)})`;
}

export function formatValue(topic: Topic, value: TopicValue): string {
  switch (topic.kind) {
    case "number":
      return typeof value === "number" ? withUnit(formatNumber(value), topic.unit) : "";
    case "boolean":
      return value === true ? "true" : "false";
    case "text":
      return typeof value === "string" ? value : "";
    case "pose":
      return typeof value === "object" && !Array.isArray(value) ? formatPose(value as Pose) : "";
    case "poses":
      return Array.isArray(value) ? `${String(value.length)} poses` : "";
    case "segments":
      return Array.isArray(value) ? `${String(value.length)} segments` : "";
  }
}

export function numericValue(value: TopicValue): number | null {
  if (typeof value === "number") {
    return value;
  }
  if (typeof value === "boolean") {
    return value ? 1 : 0;
  }
  return null;
}

export function tickStep(span: number, count: number): number {
  if (span <= 0 || count <= 0) {
    return 1;
  }
  const rough = span / count;
  const decade = DECADE ** Math.floor(Math.log10(rough));
  for (const step of TICK_STEPS) {
    if (step * decade >= rough) {
      return step * decade;
    }
  }
  return DECADE * decade;
}

export function ticks(min: number, max: number, count: number): number[] {
  const step = tickStep(max - min, count);
  const result: number[] = [];
  for (let value = Math.ceil(min / step) * step; value <= max; value += step) {
    result.push(Math.abs(value) < step * ZERO_FRACTION ? 0 : value);
  }
  return result;
}

export function formatTick(value: number, step: number): string {
  const digits = Math.max(0, -Math.floor(Math.log10(step)));
  return value.toFixed(digits);
}
