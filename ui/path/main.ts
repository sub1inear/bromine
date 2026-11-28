import { DEFAULT_FIELD } from "../fields";
import { startApp } from "../shared/app";
import { h } from "../shared/dom";
import type { Point, Pose } from "../shared/field/description";
import { drawRobot, type RobotSize } from "../shared/field/robot";
import { FieldView } from "../shared/field/view";
import { themeColor } from "../shared/theme";
import { DEFAULT_UNITS, formatLength } from "../shared/units";
import type { Route, Segment, ToPath } from "./protocol";

const ROBOT_SIZE: RobotSize = { width: 18, length: 18 };
const PATH_LINE_PX = 2;
const WAYPOINT_RADIUS_PX = 4;
const PATH_COLOR = "charts-green";
const READ_ONLY_COLOR = "descriptionForeground";
const EMPTY_TEXT = "Open a route from a C++ file to show it here";

interface Waypoint extends Point {
  readonly editable: boolean;
  readonly heading: number | null;
}

const { body, host } = startApp({ title: "Bromine Path", icon: "milestone" });
const field = new FieldView(DEFAULT_FIELD);
const title = h("span");
const problem = h("span", { class: "error" });
const position = h("span", { class: "muted" });
body.append(field.element, h("div", { class: "app-status" }, title, problem, position));

let route: Route | null = null;

function waypoint(segment: Segment): Waypoint | undefined {
  const target = segment.target;
  if (target?.type === "point") {
    return { x: target.x.inches, y: target.y.inches, editable: segment.editable, heading: null };
  }
  if (target?.type === "pose") {
    return {
      x: target.x.inches,
      y: target.y.inches,
      editable: segment.editable,
      heading: target.heading.degrees,
    };
  }
  return undefined;
}

function waypoints(current: Route): Waypoint[] {
  const points: Waypoint[] = [];
  for (const item of current.items) {
    if (item.type !== "segment" || item.kind === "turnToPoint" || item.kind === "swingToPoint") {
      continue;
    }
    const point = waypoint(item);
    if (point) {
      points.push(point);
    }
  }
  return points;
}

function drawRoute(context: CanvasRenderingContext2D, view: FieldView): void {
  if (!route) {
    return;
  }
  const points = waypoints(route);
  const pathColor = themeColor(PATH_COLOR);
  const readOnlyColor = themeColor(READ_ONLY_COLOR);
  context.lineWidth = view.pixels(PATH_LINE_PX);
  for (let index = 1; index < points.length; index++) {
    const from = points[index - 1];
    const to = points[index];
    if (!from || !to) {
      continue;
    }
    context.strokeStyle = to.editable ? pathColor : readOnlyColor;
    context.beginPath();
    context.moveTo(from.x, from.y);
    context.lineTo(to.x, to.y);
    context.stroke();
  }
  for (const point of points) {
    if (point.heading !== null) {
      const pose: Pose = { x: point.x, y: point.y, heading: point.heading };
      drawRobot(context, view, pose, ROBOT_SIZE, point.editable ? PATH_COLOR : READ_ONLY_COLOR);
    }
    context.fillStyle = point.editable ? pathColor : readOnlyColor;
    context.beginPath();
    context.arc(point.x, point.y, view.pixels(WAYPOINT_RADIUS_PX), 0, Math.PI * 2);
    context.fill();
  }
}

function receive(message: ToPath): void {
  if (message.route || message.name !== route?.name) {
    route = message.route;
  }
  title.textContent = message.name;
  problem.textContent = message.error ?? "";
  field.redraw();
}

title.textContent = EMPTY_TEXT;
field.addLayer(drawRoute);
host.onMessage((message) => {
  receive(message as ToPath);
});

field.element.addEventListener("pointermove", (event) => {
  const point = field.toField(event.offsetX, event.offsetY);
  position.textContent = `${formatLength(point.x, DEFAULT_UNITS.length)}, ${formatLength(point.y, DEFAULT_UNITS.length)}`;
});
field.element.addEventListener("pointerleave", () => {
  position.textContent = "";
});
