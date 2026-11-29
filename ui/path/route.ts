import type { Point } from "../shared/field/description";
import { boundHeading, direction, distance, headingBetween } from "./geometry";
import type { Route, Segment } from "./protocol";

export type StopKind = "position" | "aim" | "turn";

export interface Rail {
  readonly origin: Point;
  readonly heading: number;
}

export interface Stop extends Point {
  readonly segment: number;
  readonly kind: StopKind;
  readonly heading: number | null;
  readonly editable: boolean;
  readonly rail: Rail | null;
}

interface Tracked {
  last: Point | undefined;
  heading: number | undefined;
}

export function segmentsOf(route: Route): Segment[] {
  return route.items.filter((item): item is Segment => item.type === "segment");
}

export function alongRail(rail: Rail, travel: number): Point {
  const along = direction(rail.heading);
  return { x: rail.origin.x + along.x * travel, y: rail.origin.y + along.y * travel };
}

export function travelOnRail(rail: Rail, point: Point): number {
  const along = direction(rail.heading);
  return (point.x - rail.origin.x) * along.x + (point.y - rail.origin.y) * along.y;
}

function stop(segment: Segment, index: number, tracked: Tracked): Stop | undefined {
  const target = segment.target;
  const base = { segment: index, editable: segment.editable, rail: null };
  const last = tracked.last;
  switch (segment.kind) {
    case "setPose":
    case "moveToPose":
    case "moveToPoint":
      if (target?.type === "pose") {
        return {
          ...base,
          kind: "position",
          x: target.x.inches,
          y: target.y.inches,
          heading: target.heading.degrees,
        };
      }
      if (target?.type === "point") {
        return { ...base, kind: "position", x: target.x.inches, y: target.y.inches, heading: null };
      }
      return undefined;
    case "turnToPoint":
    case "swingToPoint":
      if (target?.type === "point" || target?.type === "pose") {
        return { ...base, kind: "aim", x: target.x.inches, y: target.y.inches, heading: null };
      }
      return undefined;
    case "turnToAngle":
    case "swingToAngle":
      if (target?.type === "angle" && last) {
        return { ...base, kind: "turn", x: last.x, y: last.y, heading: target.angle.degrees };
      }
      return undefined;
    case "driveBy":
      if (target?.type === "distance" && last && tracked.heading !== undefined) {
        const rail = { origin: last, heading: tracked.heading };
        const end = alongRail(rail, target.distance.inches);
        return { ...base, kind: "position", ...end, heading: null, rail };
      }
      return undefined;
    case "turnBy":
    case "swingBy":
      return undefined;
  }
}

function skip(segment: Segment, tracked: Tracked): void {
  const target = segment.target;
  const relative = segment.kind === "turnBy" || segment.kind === "swingBy";
  tracked.heading =
    relative && target?.type === "angle" && tracked.heading !== undefined
      ? boundHeading(tracked.heading + target.angle.degrees)
      : undefined;
}

function follow(found: Stop, tracked: Tracked): void {
  const last = tracked.last;
  if (found.heading !== null) {
    tracked.heading = found.heading;
  } else if (found.kind === "aim" || (found.kind === "position" && !found.rail)) {
    tracked.heading =
      last && distance(last, found) > 0 ? headingBetween(last, found) : tracked.heading;
  }
  if (found.kind === "position") {
    tracked.last = found;
  }
}

export function stopsOf(route: Route, adjust: (stop: Stop) => Stop = (stop) => stop): Stop[] {
  const stops: Stop[] = [];
  const tracked: Tracked = { last: undefined, heading: undefined };
  segmentsOf(route).forEach((segment, index) => {
    const original = stop(segment, index, tracked);
    if (!original) {
      skip(segment, tracked);
      return;
    }
    const found = adjust(original);
    stops.push(found);
    follow(found, tracked);
  });
  return stops;
}
