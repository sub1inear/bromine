import type { Point } from "../shared/field/description";
import { toDegrees, toRadians } from "../shared/units";

const FULL_TURN = 360;
const HALF_TURN = 180;
const QUARTER_TURN = 90;
const PARALLEL_EPSILON = 1e-9;

export interface MagnetReference {
  readonly source: Point;
  readonly heading: number;
}

export interface MagnetResult {
  readonly point: Point;
  readonly references: readonly MagnetReference[];
}

export function boundHeading(heading: number): number {
  const bounded = heading % FULL_TURN;
  return bounded < 0 ? bounded + FULL_TURN : bounded;
}

export function headingBetween(from: Point, to: Point): number {
  return boundHeading(toDegrees(Math.atan2(to.x - from.x, to.y - from.y)));
}

export function direction(heading: number): Point {
  const radians = toRadians(heading);
  return { x: Math.sin(radians), y: Math.cos(radians) };
}

export function distance(a: Point, b: Point): number {
  return Math.hypot(a.x - b.x, a.y - b.y);
}

export function axisReferences(source: Point): MagnetReference[] {
  return [
    { source, heading: 0 },
    { source, heading: QUARTER_TURN },
  ];
}

function closestOnLine(reference: MagnetReference, target: Point): Point {
  const along = direction(reference.heading);
  const offset =
    (target.x - reference.source.x) * along.x + (target.y - reference.source.y) * along.y;
  return { x: reference.source.x + along.x * offset, y: reference.source.y + along.y * offset };
}

function intersection(a: MagnetReference, b: MagnetReference): Point | undefined {
  const first = direction(a.heading);
  const second = direction(b.heading);
  const cross = first.x * second.y - first.y * second.x;
  if (Math.abs(cross) < PARALLEL_EPSILON) {
    return undefined;
  }
  const dx = b.source.x - a.source.x;
  const dy = b.source.y - a.source.y;
  const along = (dx * second.y - dy * second.x) / cross;
  return { x: a.source.x + first.x * along, y: a.source.y + first.y * along };
}

function closestReference(
  target: Point,
  references: readonly MagnetReference[],
): { point: Point; reference: MagnetReference } | undefined {
  let best: { point: Point; reference: MagnetReference } | undefined;
  let bestDistance = Infinity;
  for (const reference of references) {
    const point = closestOnLine(reference, target);
    const gap = distance(point, target);
    if (gap < bestDistance) {
      best = { point, reference };
      bestDistance = gap;
    }
  }
  return best;
}

export function magnet(
  target: Point,
  references: readonly MagnetReference[],
  threshold: number,
): MagnetResult {
  const first = closestReference(target, references);
  if (!first || distance(first.point, target) > threshold) {
    return { point: target, references: [] };
  }
  const crossing = closestReference(
    first.point,
    references.filter(
      (reference) => reference.heading % HALF_TURN !== first.reference.heading % HALF_TURN,
    ),
  );
  if (crossing) {
    const corner = intersection(first.reference, crossing.reference);
    if (corner && distance(corner, target) < threshold) {
      return { point: corner, references: [first.reference, crossing.reference] };
    }
  }
  return { point: first.point, references: [first.reference] };
}
