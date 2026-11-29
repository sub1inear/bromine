import { themeColor } from "../theme";
import { toRadians } from "../units";
import type { Pose } from "./description";
import type { FieldView } from "./view";

export interface RobotSize {
  readonly width: number;
  readonly length: number;
}

export const ROBOT_SIZE: RobotSize = { width: 18, length: 18 };

const OUTLINE_PX = 2;
const GHOST_DASH: readonly number[] = [4, 3];
const FILL_ALPHA = 0.2;
const ARROW_FRACTION = 0.5;
const ARROW_HEAD_FRACTION = 0.2;

export function drawRobot(
  context: CanvasRenderingContext2D,
  view: FieldView,
  pose: Pose,
  size: RobotSize,
  colorName = "charts-blue",
  ghost = false,
): void {
  const color = themeColor(colorName);
  const halfWidth = size.width / 2;
  const halfLength = size.length / 2;
  const arrow = halfLength * ARROW_FRACTION;
  const head = size.length * ARROW_HEAD_FRACTION;
  context.save();
  context.translate(pose.x, pose.y);
  context.rotate(-toRadians(pose.heading));
  if (!ghost) {
    context.fillStyle = color;
    context.globalAlpha = FILL_ALPHA;
    context.fillRect(-halfWidth, -halfLength, size.width, size.length);
    context.globalAlpha = 1;
  }
  context.strokeStyle = color;
  context.lineWidth = view.pixels(OUTLINE_PX);
  context.setLineDash(ghost ? GHOST_DASH.map((dash) => view.pixels(dash)) : []);
  context.strokeRect(-halfWidth, -halfLength, size.width, size.length);
  context.beginPath();
  context.moveTo(0, -arrow);
  context.lineTo(0, halfLength);
  context.moveTo(-head / 2, halfLength - head);
  context.lineTo(0, halfLength);
  context.lineTo(head / 2, halfLength - head);
  context.stroke();
  context.restore();
}
