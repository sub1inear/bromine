import { drawRobot, ROBOT_SIZE } from "../shared/field/robot";
import type { FieldView } from "../shared/field/view";
import { themeColor } from "../shared/theme";
import type { Stop } from "./route";

export const PATH_COLOR = "charts-green";
export const READ_ONLY_COLOR = "descriptionForeground";
export const WAYPOINT_RADIUS_PX = 5;

const PATH_LINE_PX = 2;
const AIM_LINE_PX = 1;
const AIM_DASH_PX = 4;

export interface StopStyle {
  readonly color: (stop: Stop) => string;
  readonly radius: (stop: Stop) => number;
  readonly highlight: (stop: Stop) => boolean;
}

export const PLAIN_STYLE: StopStyle = {
  color: (stop) => (stop.editable ? PATH_COLOR : READ_ONLY_COLOR),
  radius: () => WAYPOINT_RADIUS_PX,
  highlight: () => false,
};

export function drawStops(
  context: CanvasRenderingContext2D,
  view: FieldView,
  stops: readonly Stop[],
  style: StopStyle,
): void {
  const colorOf = (stop: Stop): string => themeColor(style.color(stop));
  let last: Stop | undefined;
  for (const stop of stops) {
    if (stop.kind === "position") {
      if (last) {
        context.strokeStyle = themeColor(stop.editable ? PATH_COLOR : READ_ONLY_COLOR);
        context.lineWidth = view.pixels(PATH_LINE_PX);
        context.setLineDash([]);
        context.beginPath();
        context.moveTo(last.x, last.y);
        context.lineTo(stop.x, stop.y);
        context.stroke();
      }
      last = stop;
    } else if (stop.kind === "aim" && last) {
      context.strokeStyle = colorOf(stop);
      context.lineWidth = view.pixels(AIM_LINE_PX);
      context.setLineDash([view.pixels(AIM_DASH_PX), view.pixels(AIM_DASH_PX)]);
      context.beginPath();
      context.moveTo(last.x, last.y);
      context.lineTo(stop.x, stop.y);
      context.stroke();
    }
  }
  context.setLineDash([]);
  for (const stop of stops) {
    const color = colorOf(stop);
    if (stop.heading !== null) {
      const pose = { x: stop.x, y: stop.y, heading: stop.heading };
      drawRobot(context, pose, ROBOT_SIZE, style.highlight(stop) ? style.color(stop) : null);
    }
    if (stop.kind === "turn") {
      continue;
    }
    context.beginPath();
    context.arc(stop.x, stop.y, view.pixels(style.radius(stop)), 0, Math.PI * 2);
    if (stop.kind === "aim") {
      context.strokeStyle = color;
      context.lineWidth = view.pixels(PATH_LINE_PX);
      context.stroke();
    } else {
      context.fillStyle = color;
      context.fill();
    }
  }
}
