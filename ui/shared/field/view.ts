import { h } from "../dom";
import { onThemeChange, themeColor } from "../theme";
import { toRadians } from "../units";
import type { ElementColor, ElementShape, FieldDescription, Point } from "./description";

export type FieldLayer = (context: CanvasRenderingContext2D, view: FieldView) => void;

const FIT_MARGIN = 1.05;
const ZOOM_STEP = 1.0015;
const MIN_ZOOM = 0.5;
const MAX_ZOOM = 20;
const WALL_LINE_PX = 1;
const GRID_LINE_PX = 1;
const ELEMENT_LINE_PX = 1.5;
const ELEMENT_FILL_ALPHA = 0.25;
const TILE_COLOR = "#3c3c3c";
const WALL_COLOR = "#c8c8c8";
const PAN_BUTTONS = new Set([0, 1, 2]);

const ELEMENT_COLORS: Readonly<Record<ElementColor, string>> = {
  red: "charts-red",
  blue: "charts-blue",
  neutral: "charts-yellow",
};

function traceShape(context: CanvasRenderingContext2D, shape: ElementShape): void {
  context.beginPath();
  if (shape.type === "circle") {
    context.arc(0, 0, shape.radius, 0, Math.PI * 2);
    return;
  }
  for (const { x, y } of shape.points) {
    context.lineTo(x, y);
  }
  context.closePath();
}

export class FieldView {
  readonly element: HTMLElement;
  private readonly canvas: HTMLCanvasElement;
  private readonly context: CanvasRenderingContext2D;
  private readonly layers: FieldLayer[] = [];
  private image: HTMLImageElement | undefined;
  private center: Point = { x: 0, y: 0 };
  private zoom = 1;
  private width = 0;
  private height = 0;
  private drag: { readonly pointer: number; readonly x: number; readonly y: number } | undefined;
  private frame: number | undefined;
  private readonly cleanup: (() => void)[] = [];

  constructor(private field: FieldDescription) {
    this.canvas = h("canvas", { class: "field-canvas" });
    const context = this.canvas.getContext("2d");
    if (!context) {
      throw new Error("canvas 2d context unavailable");
    }
    this.context = context;
    this.element = h("div", { class: "field-view" }, this.canvas);
    this.loadImage();
    this.listen();
  }

  get scale(): number {
    const extent = this.extent() * FIT_MARGIN;
    return (Math.min(this.width, this.height) / extent) * this.zoom;
  }

  setField(field: FieldDescription): void {
    this.field = field;
    this.loadImage();
    this.fit();
  }

  addLayer(layer: FieldLayer): () => void {
    this.layers.push(layer);
    this.redraw();
    return () => {
      const index = this.layers.indexOf(layer);
      if (index >= 0) {
        this.layers.splice(index, 1);
        this.redraw();
      }
    };
  }

  fit(): void {
    this.center = { x: 0, y: 0 };
    this.zoom = 1;
    this.redraw();
  }

  toField(screenX: number, screenY: number): Point {
    return {
      x: this.center.x + (screenX - this.width / 2) / this.scale,
      y: this.center.y - (screenY - this.height / 2) / this.scale,
    };
  }

  toScreen(point: Point): Point {
    return {
      x: this.width / 2 + (point.x - this.center.x) * this.scale,
      y: this.height / 2 - (point.y - this.center.y) * this.scale,
    };
  }

  pixels(screenPixels: number): number {
    return screenPixels / this.scale;
  }

  redraw(): void {
    if (this.frame !== undefined) {
      return;
    }
    this.frame = requestAnimationFrame(() => {
      this.frame = undefined;
      this.draw();
    });
  }

  dispose(): void {
    for (const dispose of this.cleanup.splice(0)) {
      dispose();
    }
    if (this.frame !== undefined) {
      cancelAnimationFrame(this.frame);
    }
  }

  private extent(): number {
    return this.field.image?.size ?? this.field.size + this.field.wall * 2;
  }

  private loadImage(): void {
    this.image = undefined;
    const source = this.field.image;
    if (!source) {
      return;
    }
    const image = new Image();
    image.addEventListener("load", () => {
      if (this.field.image === source) {
        this.image = image;
        this.redraw();
      }
    });
    image.src = new URL(source.file, document.baseURI).toString();
  }

  private listen(): void {
    const resize = new ResizeObserver(() => {
      this.resize();
    });
    resize.observe(this.element);
    this.cleanup.push(
      () => {
        resize.disconnect();
      },
      onThemeChange(() => {
        this.redraw();
      }),
    );
    this.canvas.addEventListener("wheel", (event) => {
      event.preventDefault();
      this.zoomAt(event.offsetX, event.offsetY, ZOOM_STEP ** -event.deltaY);
    });
    this.canvas.addEventListener("pointerdown", (event) => {
      if (!PAN_BUTTONS.has(event.button)) {
        return;
      }
      this.canvas.setPointerCapture(event.pointerId);
      this.drag = { pointer: event.pointerId, x: event.offsetX, y: event.offsetY };
    });
    this.canvas.addEventListener("pointermove", (event) => {
      if (this.drag?.pointer !== event.pointerId) {
        return;
      }
      const dx = (event.offsetX - this.drag.x) / this.scale;
      const dy = (event.offsetY - this.drag.y) / this.scale;
      this.center = { x: this.center.x - dx, y: this.center.y + dy };
      this.drag = { pointer: event.pointerId, x: event.offsetX, y: event.offsetY };
      this.redraw();
    });
    const endDrag = (event: PointerEvent): void => {
      if (this.drag?.pointer === event.pointerId) {
        this.drag = undefined;
      }
    };
    this.canvas.addEventListener("pointerup", endDrag);
    this.canvas.addEventListener("pointercancel", endDrag);
    this.canvas.addEventListener("dblclick", () => {
      this.fit();
    });
    this.canvas.addEventListener("contextmenu", (event) => {
      event.preventDefault();
    });
  }

  private zoomAt(screenX: number, screenY: number, factor: number): void {
    const before = this.toField(screenX, screenY);
    this.zoom = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, this.zoom * factor));
    const after = this.toField(screenX, screenY);
    this.center = {
      x: this.center.x + before.x - after.x,
      y: this.center.y + before.y - after.y,
    };
    this.redraw();
  }

  private resize(): void {
    const ratio = devicePixelRatio;
    this.width = this.element.clientWidth;
    this.height = this.element.clientHeight;
    this.canvas.width = Math.round(this.width * ratio);
    this.canvas.height = Math.round(this.height * ratio);
    this.canvas.style.width = `${String(this.width)}px`;
    this.canvas.style.height = `${String(this.height)}px`;
    this.draw();
  }

  private draw(): void {
    const context = this.context;
    const ratio = devicePixelRatio;
    context.setTransform(1, 0, 0, 1, 0, 0);
    context.clearRect(0, 0, this.canvas.width, this.canvas.height);
    context.setTransform(ratio, 0, 0, ratio, 0, 0);
    context.translate(this.width / 2, this.height / 2);
    context.scale(this.scale, -this.scale);
    context.translate(-this.center.x, -this.center.y);
    if (this.image && this.field.image) {
      this.drawImage(this.image, this.field.image.size);
    } else {
      this.drawTiles();
      this.drawElements();
    }
    for (const layer of this.layers) {
      context.save();
      layer(context, this);
      context.restore();
    }
  }

  private drawImage(image: HTMLImageElement, size: number): void {
    const context = this.context;
    context.save();
    context.scale(1, -1);
    context.drawImage(image, -size / 2, -size / 2, size, size);
    context.restore();
  }

  private drawTiles(): void {
    const context = this.context;
    const half = this.field.size / 2;
    const outer = half + this.field.wall;
    context.fillStyle = WALL_COLOR;
    context.fillRect(-outer, -outer, outer * 2, outer * 2);
    context.fillStyle = TILE_COLOR;
    context.fillRect(-half, -half, this.field.size, this.field.size);
    context.strokeStyle = themeColor("charts-lines");
    context.lineWidth = this.pixels(GRID_LINE_PX);
    const tile = this.field.size / this.field.tiles;
    context.beginPath();
    for (let index = 1; index < this.field.tiles; index++) {
      const offset = -half + tile * index;
      context.moveTo(offset, -half);
      context.lineTo(offset, half);
      context.moveTo(-half, offset);
      context.lineTo(half, offset);
    }
    context.stroke();
    context.strokeStyle = themeColor("charts-foreground");
    context.lineWidth = this.pixels(WALL_LINE_PX);
    context.strokeRect(-half, -half, this.field.size, this.field.size);
  }

  private drawElements(): void {
    const context = this.context;
    context.lineWidth = this.pixels(ELEMENT_LINE_PX);
    for (const element of this.field.elements) {
      const shape = this.field.shapes[element.kind];
      if (!shape) {
        continue;
      }
      const color = themeColor(ELEMENT_COLORS[element.color]);
      context.save();
      context.translate(element.x, element.y);
      context.rotate(-toRadians(element.heading));
      traceShape(context, shape);
      context.fillStyle = color;
      context.globalAlpha = ELEMENT_FILL_ALPHA;
      context.fill();
      context.globalAlpha = 1;
      context.strokeStyle = color;
      context.stroke();
      context.restore();
    }
  }
}
