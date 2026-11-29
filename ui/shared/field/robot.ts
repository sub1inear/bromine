import { themeColor } from "../theme";
import { toRadians } from "../units";
import type { Pose } from "./description";

export interface RobotSize {
  readonly width: number;
  readonly length: number;
}

export const ROBOT_SIZE: RobotSize = { width: 18, length: 18 };

const FIELD_SIZE_IN = 144;
const LINE_FRACTION = 1 / 600;
const LINE_IN = FIELD_SIZE_IN * LINE_FRACTION;
const HIGHLIGHT_LINE_FACTOR = 2;
const BODY_FILL = "#ffffff3f";
const OUTLINE = "#000000";
const FRONT_LINE = "#ffffff";
const GHOST_DASH_IN: readonly number[] = [2, 1.5];

export function drawRobot(
  context: CanvasRenderingContext2D,
  pose: Pose,
  size: RobotSize,
  outlineColorName: string | null = null,
  ghost = false,
): void {
  const halfWidth = size.width / 2;
  const halfLength = size.length / 2;
  const outlined = outlineColorName !== null;
  context.save();
  context.translate(pose.x, pose.y);
  context.rotate(-toRadians(pose.heading));
  if (!ghost) {
    context.fillStyle = BODY_FILL;
    context.fillRect(-halfWidth, -halfLength, size.width, size.length);
  }
  context.strokeStyle = outlined ? themeColor(outlineColorName) : OUTLINE;
  context.lineWidth = outlined ? LINE_IN * HIGHLIGHT_LINE_FACTOR : LINE_IN;
  context.setLineDash(ghost ? GHOST_DASH_IN : []);
  context.strokeRect(-halfWidth, -halfLength, size.width, size.length);
  context.setLineDash([]);
  context.strokeStyle = FRONT_LINE;
  context.lineWidth = LINE_IN;
  context.beginPath();
  context.moveTo(0, 0);
  context.lineTo(0, halfLength);
  context.stroke();
  context.restore();
}
