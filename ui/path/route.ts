import type { Point } from "../shared/field/description";
import type { Route, Segment } from "./protocol";

export type StopKind = "position" | "aim" | "turn";

export interface Stop extends Point {
  readonly segment: number;
  readonly kind: StopKind;
  readonly heading: number | null;
  readonly editable: boolean;
}

export function segmentsOf(route: Route): Segment[] {
  return route.items.filter((item): item is Segment => item.type === "segment");
}

function stop(segment: Segment, index: number, last: Point | undefined): Stop | undefined {
  const target = segment.target;
  const base = { segment: index, editable: segment.editable };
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
    case "turnBy":
    case "swingBy":
      return undefined;
  }
}

export function stopsOf(route: Route, adjust: (stop: Stop) => Stop = (stop) => stop): Stop[] {
  const stops: Stop[] = [];
  let last: Point | undefined;
  segmentsOf(route).forEach((segment, index) => {
    const original = stop(segment, index, last);
    if (!original) {
      return;
    }
    const found = adjust(original);
    stops.push(found);
    if (found.kind === "position") {
      last = found;
    }
  });
  return stops;
}
