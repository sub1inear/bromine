import type { FieldDescription, Point } from "../shared/field/description";
import { drawRobot, type RobotSize } from "../shared/field/robot";
import type { FieldView } from "../shared/field/view";
import { themeColor } from "../shared/theme";
import {
  axisReferences,
  boundHeading,
  direction,
  distance,
  headingBetween,
  magnet,
  type MagnetReference,
} from "./geometry";
import type { Edit, Route } from "./protocol";
import { alongRail, segmentsOf, type Stop, stopsOf, travelOnRail } from "./route";

export interface RouteCanvasEvents {
  readonly select: (segment: number | null) => void;
  readonly edit: (edit: Edit) => void;
}

interface Preview {
  readonly x: number;
  readonly y: number;
  readonly heading: number | null;
  readonly travel: number | null;
}

type Gesture =
  | {
      readonly kind: "move";
      readonly pointer: number;
      readonly stop: Stop;
      readonly offset: Point;
      moved: boolean;
    }
  | { readonly kind: "heading"; readonly pointer: number; readonly stop: Stop; moved: boolean }
  | { readonly kind: "remove"; readonly pointer: number; readonly stop: Stop }
  | { readonly kind: "click"; readonly pointer: number; readonly screen: Point };

type Hit = { readonly stop: Stop; readonly handle: boolean };

const ROBOT_SIZE: RobotSize = { width: 18, length: 18 };
const LEFT_BUTTON = 0;
const RIGHT_BUTTON = 2;
const PATH_LINE_PX = 2;
const AIM_LINE_PX = 1;
const AIM_DASH_PX = 4;
const GUIDE_LINE_PX = 1;
const GUIDE_DASH_PX = 6;
const WAYPOINT_RADIUS_PX = 5;
const SELECTED_RADIUS_PX = 7;
const HIT_RADIUS_PX = 10;
const HANDLE_RADIUS_PX = 5;
const HANDLE_GAP_PX = 18;
const CLICK_SLOP_PX = 4;
const MAGNET_PX = 12;
const GUIDE_EXTENT_IN = 400;
const POSITION_STEP_IN = 0.1;
const HEADING_STEP_DEG = 0.1;
const HEADING_SNAP_DEG = 15;
const PATH_COLOR = "charts-green";
const SELECTED_COLOR = "charts-orange";
const READ_ONLY_COLOR = "descriptionForeground";
const GUIDE_COLOR = "charts-purple";
const POINTER_CURSOR = "pointer";
const GRAB_CURSOR = "grabbing";

function roundTo(value: number, step: number): number {
  return Math.round(value / step) * step;
}

export class RouteCanvas {
  private route: Route | null = null;
  private selected: number | null = null;
  private readonly previews = new Map<number, Preview>();
  private gesture: Gesture | undefined;
  private guides: readonly MagnetReference[] = [];

  constructor(
    private readonly view: FieldView,
    private readonly field: FieldDescription,
    private readonly events: RouteCanvasEvents,
  ) {
    view.addLayer((context) => {
      this.draw(context);
    });
    const element = view.element;
    element.addEventListener(
      "pointerdown",
      (event) => {
        this.pointerDown(event);
      },
      { capture: true },
    );
    element.addEventListener(
      "pointermove",
      (event) => {
        this.pointerMove(event);
      },
      { capture: true },
    );
    element.addEventListener("pointerup", (event) => {
      this.pointerUp(event);
    });
    element.addEventListener("pointercancel", () => {
      this.cancel();
    });
  }

  setRoute(route: Route | null): void {
    this.route = route;
    this.previews.clear();
    if (this.gesture?.kind !== "click") {
      this.gesture = undefined;
      this.guides = [];
    }
    this.view.redraw();
  }

  setSelected(segment: number | null): void {
    this.selected = segment;
    this.view.redraw();
  }

  private stops(): Stop[] {
    if (!this.route) {
      return [];
    }
    return stopsOf(this.route, (stop) => {
      const preview = this.previews.get(stop.segment);
      if (!preview) {
        return stop;
      }
      const moved = stop.kind === "turn" ? { x: stop.x, y: stop.y } : preview;
      return { ...stop, x: moved.x, y: moved.y, heading: preview.heading ?? stop.heading };
    });
  }

  private handlePoint(stop: Stop): Point | undefined {
    if (stop.heading === null) {
      return undefined;
    }
    const along = direction(stop.heading);
    const reach = ROBOT_SIZE.length / 2 + this.view.pixels(HANDLE_GAP_PX);
    return { x: stop.x + along.x * reach, y: stop.y + along.y * reach };
  }

  private hit(screenX: number, screenY: number): Hit | undefined {
    const screen = { x: screenX, y: screenY };
    const stops = this.stops();
    const selected = stops.filter((stop) => stop.segment === this.selected);
    for (const stop of selected) {
      const handle = this.handlePoint(stop);
      if (handle && distance(this.view.toScreen(handle), screen) <= HIT_RADIUS_PX) {
        return { stop, handle: true };
      }
    }
    const ordered = [...selected, ...stops.reverse()];
    for (const stop of ordered) {
      if (stop.kind !== "turn" && distance(this.view.toScreen(stop), screen) <= HIT_RADIUS_PX) {
        return { stop, handle: false };
      }
    }
    return undefined;
  }

  private pointerDown(event: PointerEvent): void {
    if (this.gesture) {
      return;
    }
    const found = this.hit(event.offsetX, event.offsetY);
    if (!found) {
      if (event.button === LEFT_BUTTON && this.route) {
        this.gesture = {
          kind: "click",
          pointer: event.pointerId,
          screen: { x: event.offsetX, y: event.offsetY },
        };
      }
      return;
    }
    event.stopPropagation();
    event.preventDefault();
    const { stop, handle } = found;
    if (event.button === RIGHT_BUTTON) {
      this.gesture = { kind: "remove", pointer: event.pointerId, stop };
    } else if (event.button === LEFT_BUTTON) {
      this.events.select(stop.segment);
      if (stop.editable) {
        const pointer = this.view.toField(event.offsetX, event.offsetY);
        this.gesture = handle
          ? { kind: "heading", pointer: event.pointerId, stop, moved: false }
          : {
              kind: "move",
              pointer: event.pointerId,
              stop,
              offset: { x: stop.x - pointer.x, y: stop.y - pointer.y },
              moved: false,
            };
      }
    }
    if (this.gesture) {
      this.view.element.setPointerCapture(event.pointerId);
    }
  }

  private pointerMove(event: PointerEvent): void {
    const gesture = this.gesture;
    if (!gesture || gesture.pointer !== event.pointerId) {
      if (!gesture) {
        this.view.element.style.cursor = this.hit(event.offsetX, event.offsetY)
          ? POINTER_CURSOR
          : "";
      }
      return;
    }
    if (gesture.kind === "click") {
      const moved = distance(gesture.screen, { x: event.offsetX, y: event.offsetY });
      if (moved > CLICK_SLOP_PX) {
        this.gesture = undefined;
      }
      return;
    }
    if (gesture.kind === "remove") {
      return;
    }
    event.stopPropagation();
    this.view.element.style.cursor = GRAB_CURSOR;
    const pointer = this.view.toField(event.offsetX, event.offsetY);
    gesture.moved = true;
    if (gesture.kind === "move") {
      const wanted = { x: pointer.x + gesture.offset.x, y: pointer.y + gesture.offset.y };
      const placed = event.shiftKey ? this.attract(wanted, gesture.stop) : wanted;
      const rail = gesture.stop.rail;
      if (rail) {
        const travel = roundTo(travelOnRail(rail, placed), POSITION_STEP_IN);
        this.previews.set(gesture.stop.segment, {
          ...alongRail(rail, travel),
          heading: null,
          travel,
        });
      } else {
        this.previews.set(gesture.stop.segment, {
          x: roundTo(placed.x, POSITION_STEP_IN),
          y: roundTo(placed.y, POSITION_STEP_IN),
          heading: null,
          travel: null,
        });
      }
    } else {
      const heading = headingBetween(gesture.stop, pointer);
      const step = event.shiftKey ? HEADING_SNAP_DEG : HEADING_STEP_DEG;
      this.previews.set(gesture.stop.segment, {
        x: gesture.stop.x,
        y: gesture.stop.y,
        heading: boundHeading(roundTo(heading, step)),
        travel: null,
      });
    }
    this.view.redraw();
  }

  private pointerUp(event: PointerEvent): void {
    const gesture = this.gesture;
    if (!gesture || gesture.pointer !== event.pointerId) {
      return;
    }
    this.gesture = undefined;
    this.guides = [];
    this.view.element.style.cursor = "";
    switch (gesture.kind) {
      case "click":
        this.insertAt(this.view.toField(event.offsetX, event.offsetY));
        break;
      case "remove":
        if (gesture.stop.editable) {
          this.events.edit({ type: "delete", segment: gesture.stop.segment });
          this.events.select(null);
        }
        break;
      case "move": {
        const preview = this.previews.get(gesture.stop.segment);
        if (!gesture.moved || !preview) {
          break;
        }
        if (preview.travel !== null) {
          this.events.edit({
            type: "setDistance",
            segment: gesture.stop.segment,
            distance: preview.travel,
          });
        } else {
          this.events.edit({
            type: "moveWaypoint",
            segment: gesture.stop.segment,
            x: preview.x,
            y: preview.y,
          });
        }
        break;
      }
      case "heading": {
        const heading = this.previews.get(gesture.stop.segment)?.heading;
        if (gesture.moved && heading !== undefined && heading !== null) {
          this.events.edit({ type: "setHeading", segment: gesture.stop.segment, heading });
        }
        break;
      }
    }
    this.view.redraw();
  }

  private cancel(): void {
    if (this.gesture && this.gesture.kind !== "click") {
      this.previews.delete(this.gesture.stop.segment);
    }
    this.gesture = undefined;
    this.guides = [];
    this.view.element.style.cursor = "";
    this.view.redraw();
  }

  private insertAt(point: Point): void {
    if (!this.route) {
      return;
    }
    const count = segmentsOf(this.route).length;
    const after = this.selected ?? count - 1;
    this.events.edit({
      type: "insert",
      after,
      kind: "moveToPoint",
      asynchronous: false,
      x: roundTo(point.x, POSITION_STEP_IN),
      y: roundTo(point.y, POSITION_STEP_IN),
    });
    this.events.select(after + 1);
  }

  private references(moving: Stop): MagnetReference[] {
    const stops = this.stops().filter((stop) => stop.kind !== "turn");
    const references: MagnetReference[] = [];
    for (const stop of stops) {
      if (stop.segment !== moving.segment) {
        references.push(...axisReferences(stop));
      }
    }
    references.push(...axisReferences(moving));
    const positions = stops.filter((stop) => stop.kind === "position");
    const index = positions.findIndex((stop) => stop.segment === moving.segment);
    const sibling = (near: Stop | undefined, far: Stop | undefined): void => {
      if (near && far && distance(near, far) > 0) {
        references.push({ source: near, heading: headingBetween(near, far) });
      }
    };
    if (index >= 0) {
      sibling(positions[index - 1], positions[index - 2]);
      sibling(positions[index + 1], positions[index + 2]);
    }
    for (const element of this.field.elements) {
      references.push(...axisReferences(element));
    }
    return references;
  }

  private gridReferences(point: Point): MagnetReference[] {
    const tile = this.field.size / this.field.tiles;
    return axisReferences({ x: roundTo(point.x, tile), y: roundTo(point.y, tile) });
  }

  private attract(point: Point, moving: Stop): Point {
    const references = [...this.references(moving), ...this.gridReferences(point)];
    const result = magnet(point, references, this.view.pixels(MAGNET_PX));
    this.guides = result.references;
    return result.point;
  }

  private colorName(stop: Stop): string {
    if (stop.segment === this.selected) {
      return SELECTED_COLOR;
    }
    return stop.editable ? PATH_COLOR : READ_ONLY_COLOR;
  }

  private draw(context: CanvasRenderingContext2D): void {
    if (!this.route) {
      return;
    }
    const view = this.view;
    const stops = this.stops();
    const colorOf = (stop: Stop): string => themeColor(this.colorName(stop));
    this.drawGuides(context);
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
        drawRobot(context, view, pose, ROBOT_SIZE, this.colorName(stop));
      }
      if (stop.kind === "turn") {
        continue;
      }
      const radius = view.pixels(
        stop.segment === this.selected ? SELECTED_RADIUS_PX : WAYPOINT_RADIUS_PX,
      );
      context.beginPath();
      context.arc(stop.x, stop.y, radius, 0, Math.PI * 2);
      if (stop.kind === "aim") {
        context.strokeStyle = color;
        context.lineWidth = view.pixels(PATH_LINE_PX);
        context.stroke();
      } else {
        context.fillStyle = color;
        context.fill();
      }
    }
    for (const stop of stops) {
      if (stop.segment === this.selected && stop.editable) {
        this.drawHandle(context, stop);
      }
    }
  }

  private drawHandle(context: CanvasRenderingContext2D, stop: Stop): void {
    const handle = this.handlePoint(stop);
    if (!handle) {
      return;
    }
    const color = themeColor(SELECTED_COLOR);
    context.strokeStyle = color;
    context.fillStyle = color;
    context.lineWidth = this.view.pixels(AIM_LINE_PX);
    context.beginPath();
    context.moveTo(stop.x, stop.y);
    context.lineTo(handle.x, handle.y);
    context.stroke();
    context.beginPath();
    context.arc(handle.x, handle.y, this.view.pixels(HANDLE_RADIUS_PX), 0, Math.PI * 2);
    context.fill();
  }

  private drawGuides(context: CanvasRenderingContext2D): void {
    if (this.guides.length === 0) {
      return;
    }
    context.strokeStyle = themeColor(GUIDE_COLOR);
    context.lineWidth = this.view.pixels(GUIDE_LINE_PX);
    context.setLineDash([this.view.pixels(GUIDE_DASH_PX), this.view.pixels(GUIDE_DASH_PX)]);
    for (const guide of this.guides) {
      const along = direction(guide.heading);
      context.beginPath();
      context.moveTo(
        guide.source.x - along.x * GUIDE_EXTENT_IN,
        guide.source.y - along.y * GUIDE_EXTENT_IN,
      );
      context.lineTo(
        guide.source.x + along.x * GUIDE_EXTENT_IN,
        guide.source.y + along.y * GUIDE_EXTENT_IN,
      );
      context.stroke();
    }
    context.setLineDash([]);
  }
}
