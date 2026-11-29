import { h, iconButton } from "../shared/dom";
import { onThemeChange, themeColor } from "../shared/theme";
import { formatTick, tickStep } from "./format";
import type { ViewContext } from "./views";

export interface Margins {
  readonly left: number;
  readonly right: number;
  readonly top: number;
  readonly bottom: number;
}

export interface PlotFrame {
  readonly context: CanvasRenderingContext2D;
  readonly width: number;
  readonly height: number;
  readonly left: number;
  readonly right: number;
  readonly top: number;
  readonly bottom: number;
  readonly start: number;
  readonly end: number;
  readonly font: string;
  x(time: number): number;
}

export interface PlotOptions {
  readonly margins: () => Margins;
  readonly draw: (frame: PlotFrame) => void;
  readonly timeLabels: boolean;
}

const LIVE_SPAN = 10;
const MIN_SPAN = 0.01;
const MAX_SPAN = 24 * 60 * 60;
const ZOOM_STEP = 1.0015;
const CLICK_SLOP_PX = 3;
const TIME_TICK_PX = 90;
const TICK_LABEL_GAP_PX = 4;
const FONT_SIZE_PX = 11;
const CURSOR_LINE_PX = 1;
const SELECTION_ALPHA = 0.15;
const LEFT_BUTTON = 0;
const EMPTY_SPAN = 1;

interface Drag {
  readonly pointer: number;
  readonly startX: number;
  readonly startTime: number;
  readonly select: boolean;
  lastX: number;
  moved: boolean;
}

export class TimePlot {
  readonly element: HTMLElement;
  private readonly canvas = h("canvas", { class: "scope-plot-canvas" });
  private readonly context2d: CanvasRenderingContext2D;
  private readonly followButton: HTMLButtonElement;
  private width = 0;
  private height = 0;
  private span = LIVE_SPAN;
  private fixedEnd: number | null = null;
  private drag: Drag | undefined;
  private frame: number | undefined;
  private readonly cleanup: (() => void)[] = [];

  constructor(
    private readonly view: ViewContext,
    private readonly options: PlotOptions,
  ) {
    const context = this.canvas.getContext("2d");
    if (!context) {
      throw new Error("canvas 2d context unavailable");
    }
    this.context2d = context;
    this.followButton = iconButton("debug-continue", "Follow the latest data", () => {
      this.follow();
    });
    this.followButton.classList.add("scope-plot-follow");
    this.element = h("div", { class: "scope-plot" }, this.canvas, this.followButton);
    this.listen();
    this.refreshFollow();
  }

  get following(): boolean {
    return this.fixedEnd === null;
  }

  follow(): void {
    this.fixedEnd = null;
    this.view.cursor.set(null);
    this.refreshFollow();
    this.redraw();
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

  window(): { readonly start: number; readonly end: number } {
    const data = this.view.data;
    if (this.fixedEnd !== null) {
      return { start: this.fixedEnd - this.span, end: this.fixedEnd };
    }
    if (data.live) {
      return { start: data.end - this.span, end: data.end };
    }
    const end = Math.max(data.end, data.start + EMPTY_SPAN);
    return { start: data.start, end };
  }

  private refreshFollow(): void {
    this.followButton.hidden = this.following;
  }

  private plotWidth(): number {
    const margins = this.options.margins();
    return Math.max(this.width - margins.left - margins.right, 1);
  }

  private timeAt(offsetX: number): number {
    const { start, end } = this.window();
    const margins = this.options.margins();
    return start + ((offsetX - margins.left) / this.plotWidth()) * (end - start);
  }

  private fix(start: number, end: number): void {
    this.span = Math.min(Math.max(end - start, MIN_SPAN), MAX_SPAN);
    this.fixedEnd = start + this.span;
    this.refreshFollow();
  }

  private listen(): void {
    const resize = new ResizeObserver(() => {
      this.resize();
    });
    resize.observe(this.element);
    const redraw = (): void => {
      this.redraw();
    };
    this.cleanup.push(
      () => {
        resize.disconnect();
      },
      onThemeChange(redraw),
      this.view.data.onChange(redraw),
      this.view.cursor.onChange(redraw),
      this.view.selection.onChange(redraw),
    );
    this.canvas.addEventListener("wheel", (event) => {
      event.preventDefault();
      this.zoom(event.offsetX, ZOOM_STEP ** event.deltaY);
    });
    this.canvas.addEventListener("pointerdown", (event) => {
      if (event.button !== LEFT_BUTTON) {
        return;
      }
      this.canvas.setPointerCapture(event.pointerId);
      this.drag = {
        pointer: event.pointerId,
        startX: event.offsetX,
        startTime: this.timeAt(event.offsetX),
        select: event.shiftKey,
        lastX: event.offsetX,
        moved: false,
      };
    });
    this.canvas.addEventListener("pointermove", (event) => {
      const drag = this.drag;
      if (drag?.pointer !== event.pointerId) {
        return;
      }
      if (Math.abs(event.offsetX - drag.startX) > CLICK_SLOP_PX) {
        drag.moved = true;
      }
      if (!drag.moved) {
        return;
      }
      if (drag.select) {
        const time = this.timeAt(event.offsetX);
        this.view.selection.set({
          start: Math.min(drag.startTime, time),
          end: Math.max(drag.startTime, time),
        });
      } else {
        const { start, end } = this.window();
        const shift = ((event.offsetX - drag.lastX) / this.plotWidth()) * (end - start);
        this.fix(start - shift, end - shift);
        this.redraw();
      }
      drag.lastX = event.offsetX;
    });
    const endDrag = (event: PointerEvent): void => {
      const drag = this.drag;
      if (drag?.pointer !== event.pointerId) {
        return;
      }
      this.drag = undefined;
      if (drag.moved || event.type === "pointercancel") {
        return;
      }
      if (drag.select) {
        this.view.selection.set(null);
      } else {
        this.view.cursor.set(this.clampTime(drag.startTime));
      }
    };
    this.canvas.addEventListener("pointerup", endDrag);
    this.canvas.addEventListener("pointercancel", endDrag);
    this.canvas.addEventListener("dblclick", () => {
      this.follow();
    });
  }

  private clampTime(time: number): number {
    const data = this.view.data;
    return Math.min(Math.max(time, data.start), data.end);
  }

  private zoom(offsetX: number, factor: number): void {
    const { start, end } = this.window();
    const span = Math.min(Math.max((end - start) * factor, MIN_SPAN), MAX_SPAN);
    if (this.following && this.view.data.live) {
      this.span = span;
    } else {
      const anchor = this.timeAt(offsetX);
      const ratio = (anchor - start) / (end - start);
      this.fix(anchor - ratio * span, anchor - ratio * span + span);
    }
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
    const context = this.context2d;
    const ratio = devicePixelRatio;
    context.setTransform(1, 0, 0, 1, 0, 0);
    context.clearRect(0, 0, this.canvas.width, this.canvas.height);
    context.setTransform(ratio, 0, 0, ratio, 0, 0);
    if (this.width === 0 || this.height === 0) {
      return;
    }
    const margins = this.options.margins();
    const { start, end } = this.window();
    const left = margins.left;
    const right = this.width - margins.right;
    const top = margins.top;
    const bottom = this.height - margins.bottom;
    const plotWidth = this.plotWidth();
    const font = `${String(FONT_SIZE_PX)}px ${getComputedStyle(this.element).fontFamily}`;
    const frame: PlotFrame = {
      context,
      width: this.width,
      height: this.height,
      left,
      right,
      top,
      bottom,
      start,
      end,
      font,
      x: (time) => left + ((time - start) / (end - start)) * plotWidth,
    };
    this.drawTimeGrid(frame);
    context.save();
    this.options.draw(frame);
    context.restore();
    this.drawSelection(frame);
    this.drawCursor(frame);
  }

  private drawTimeGrid(frame: PlotFrame): void {
    const context = frame.context;
    const step = tickStep(frame.end - frame.start, (frame.right - frame.left) / TIME_TICK_PX);
    context.strokeStyle = themeColor("charts-lines");
    context.fillStyle = themeColor("descriptionForeground");
    context.lineWidth = 1;
    context.font = frame.font;
    context.textAlign = "center";
    context.textBaseline = "top";
    context.beginPath();
    for (let index = Math.ceil(frame.start / step); index * step <= frame.end; index++) {
      const time = index * step;
      const x = Math.round(frame.x(time)) + 0.5;
      context.moveTo(x, frame.top);
      context.lineTo(x, frame.bottom);
      if (this.options.timeLabels) {
        context.fillText(formatTick(time, step), x, frame.bottom + TICK_LABEL_GAP_PX);
      }
    }
    context.stroke();
  }

  private drawSelection(frame: PlotFrame): void {
    const selection = this.view.selection.value;
    if (!selection) {
      return;
    }
    const context = frame.context;
    const start = Math.max(frame.x(selection.start), frame.left);
    const end = Math.min(frame.x(selection.end), frame.right);
    if (end <= start) {
      return;
    }
    context.fillStyle = themeColor("focusBorder");
    context.globalAlpha = SELECTION_ALPHA;
    context.fillRect(start, frame.top, end - start, frame.bottom - frame.top);
    context.globalAlpha = 1;
  }

  private drawCursor(frame: PlotFrame): void {
    const time = this.view.cursor.time;
    if (time === null) {
      return;
    }
    const x = Math.round(frame.x(time)) + 0.5;
    if (x < frame.left || x > frame.right) {
      return;
    }
    const context = frame.context;
    context.strokeStyle = themeColor("focusBorder");
    context.lineWidth = CURSOR_LINE_PX;
    context.beginPath();
    context.moveTo(x, frame.top);
    context.lineTo(x, frame.bottom);
    context.stroke();
  }
}
