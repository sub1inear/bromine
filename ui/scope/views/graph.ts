import { h, iconButton } from "../../shared/dom";
import { themeColor } from "../../shared/theme";
import { lastAtOrBefore } from "../data";
import { formatTick, formatValue, numericValue, seriesColor, tickStep } from "../format";
import { TimePlot, type Margins, type PlotFrame } from "../plot";
import { isRecord, readChoice } from "../read";
import { TopicSelect } from "../topics";
import type { ScopeView, ViewContext, ViewSettings } from "../views";

const AXES = ["left", "right"] as const;

type Axis = (typeof AXES)[number];

interface Line {
  readonly topic: string;
  readonly axis: Axis;
}

interface Range {
  min: number;
  max: number;
}

const AXIS_MARGIN_PX = 56;
const EDGE_MARGIN_PX = 12;
const TOP_MARGIN_PX = 8;
const BOTTOM_MARGIN_PX = 20;
const VALUE_TICK_PX = 40;
const LABEL_GAP_PX = 6;
const LINE_PX = 1.5;
const RANGE_PADDING = 0.05;
const FLAT_PADDING = 1;
const DENSE_POINTS_PER_PX = 2;
const EMPTY_TEXT = "Add a number or boolean topic to plot it";

function readLines(value: unknown): Line[] {
  if (!isRecord(value) || !Array.isArray(value.lines)) {
    return [];
  }
  const lines: Line[] = [];
  for (const line of value.lines as unknown[]) {
    if (isRecord(line) && typeof line.topic === "string") {
      lines.push({ topic: line.topic, axis: readChoice(line.axis, AXES, "left") });
    }
  }
  return lines;
}

export class GraphView implements ScopeView {
  readonly element: HTMLElement;
  private readonly plot: TimePlot;
  private readonly picker: TopicSelect;
  private readonly legend = h("div", { class: "scope-legend" });
  private readonly values = new Map<string, HTMLElement>();
  private lines: Line[];
  private readonly cleanup: (() => void)[] = [];

  constructor(
    private readonly context: ViewContext,
    private readonly settings: ViewSettings,
  ) {
    this.lines = readLines(settings.value);
    this.picker = new TopicSelect(context.data, {
      kinds: ["number", "boolean"],
      placeholder: "Add line",
      hidden: () => new Set(this.lines.map((line) => line.topic)),
      pick: (topic) => {
        this.setLines([...this.lines, { topic, axis: "left" }]);
      },
    });
    this.plot = new TimePlot(context, {
      margins: () => this.margins(),
      draw: (frame) => {
        this.draw(frame);
      },
      timeLabels: true,
    });
    this.element = h(
      "div",
      { class: "scope-view" },
      h("div", { class: "scope-view-toolbar" }, this.picker.element, this.legend),
      this.plot.element,
    );
    const refresh = (): void => {
      this.refreshValues();
    };
    this.cleanup.push(context.data.onChange(refresh), context.cursor.onChange(refresh));
    this.renderLegend();
  }

  dispose(): void {
    this.plot.dispose();
    this.picker.dispose();
    for (const dispose of this.cleanup.splice(0)) {
      dispose();
    }
  }

  private setLines(lines: Line[]): void {
    this.lines = lines;
    this.settings.save({ lines });
    this.picker.fill();
    this.renderLegend();
    this.plot.redraw();
  }

  private renderLegend(): void {
    this.values.clear();
    const chips = this.lines.map((line, index) => {
      const value = h("span", { class: "muted" });
      this.values.set(line.topic, value);
      const swatch = h("span", { class: "scope-swatch" });
      swatch.style.background = `var(--vscode-${seriesColor(index)})`;
      const other: Axis = line.axis === "left" ? "right" : "left";
      return h(
        "span",
        { class: "scope-chip" },
        swatch,
        h("span", {}, line.topic),
        value,
        iconButton(
          line.axis === "left" ? "arrow-left" : "arrow-right",
          `On the ${line.axis} axis. Move to the ${other} axis`,
          () => {
            this.setLines(
              this.lines.map((each) => (each === line ? { ...each, axis: other } : each)),
            );
          },
        ),
        iconButton("close", `Remove ${line.topic}`, () => {
          this.setLines(this.lines.filter((each) => each !== line));
        }),
      );
    });
    this.legend.replaceChildren(
      ...(chips.length > 0 ? chips : [h("span", { class: "muted" }, EMPTY_TEXT)]),
    );
    this.refreshValues();
  }

  private refreshValues(): void {
    const data = this.context.data;
    for (const [name, element] of this.values) {
      const topic = data.topic(name);
      const sample = data.sampleAt(name, this.context.cursor.time);
      element.textContent = topic && sample ? formatValue(topic, sample.value) : "";
    }
  }

  private margins(): Margins {
    const has = (axis: Axis): boolean => this.lines.some((line) => line.axis === axis);
    return {
      left: has("left") ? AXIS_MARGIN_PX : EDGE_MARGIN_PX,
      right: has("right") ? AXIS_MARGIN_PX : EDGE_MARGIN_PX,
      top: TOP_MARGIN_PX,
      bottom: BOTTOM_MARGIN_PX,
    };
  }

  private visibleRange(axis: Axis, start: number, end: number): Range | null {
    let range: Range | null = null;
    for (const line of this.lines) {
      const column = line.axis === axis ? this.context.data.column(line.topic) : undefined;
      if (!column) {
        continue;
      }
      const first = Math.max(lastAtOrBefore(column.times, start), 0);
      for (let index = first; index < column.times.length; index++) {
        const time = column.times[index] ?? 0;
        const raw = column.values[index];
        const value = raw === undefined ? null : numericValue(raw);
        if (value !== null) {
          range ??= { min: value, max: value };
          range.min = Math.min(range.min, value);
          range.max = Math.max(range.max, value);
        }
        if (time > end) {
          break;
        }
      }
    }
    if (!range) {
      return null;
    }
    const span = range.max - range.min;
    const padding = span === 0 ? FLAT_PADDING : span * RANGE_PADDING;
    return { min: range.min - padding, max: range.max + padding };
  }

  private draw(frame: PlotFrame): void {
    const ranges: Partial<Record<Axis, Range>> = {};
    for (const axis of AXES) {
      const range = this.visibleRange(axis, frame.start, frame.end);
      if (range) {
        ranges[axis] = range;
      }
    }
    const gridAxis: Axis = ranges.left ? "left" : "right";
    for (const axis of AXES) {
      const range = ranges[axis];
      if (range) {
        this.drawAxis(frame, axis, range, axis === gridAxis);
      }
    }
    const context = frame.context;
    context.beginPath();
    context.rect(frame.left, frame.top, frame.right - frame.left, frame.bottom - frame.top);
    context.clip();
    this.lines.forEach((line, index) => {
      const range = ranges[line.axis];
      if (range) {
        this.drawLine(frame, line.topic, range, seriesColor(index));
      }
    });
  }

  private drawAxis(frame: PlotFrame, axis: Axis, range: Range, grid: boolean): void {
    const context = frame.context;
    const height = frame.bottom - frame.top;
    const step = tickStep(range.max - range.min, height / VALUE_TICK_PX);
    const y = (value: number): number =>
      frame.bottom - ((value - range.min) / (range.max - range.min)) * height;
    context.font = frame.font;
    context.fillStyle = themeColor("descriptionForeground");
    context.strokeStyle = themeColor("charts-lines");
    context.lineWidth = 1;
    context.textBaseline = "middle";
    context.textAlign = axis === "left" ? "right" : "left";
    const labelX = axis === "left" ? frame.left - LABEL_GAP_PX : frame.right + LABEL_GAP_PX;
    context.beginPath();
    for (let index = Math.ceil(range.min / step); index * step <= range.max; index++) {
      const value = index * step;
      const at = Math.round(y(value)) + 0.5;
      if (grid) {
        context.moveTo(frame.left, at);
        context.lineTo(frame.right, at);
      }
      context.fillText(formatTick(value, step), labelX, at);
    }
    context.stroke();
  }

  private drawLine(frame: PlotFrame, topic: string, range: Range, color: string): void {
    const column = this.context.data.column(topic);
    if (!column) {
      return;
    }
    const context = frame.context;
    const height = frame.bottom - frame.top;
    const y = (value: number): number =>
      frame.bottom - ((value - range.min) / (range.max - range.min)) * height;
    const first = Math.max(lastAtOrBefore(column.times, frame.start), 0);
    const last = Math.min(lastAtOrBefore(column.times, frame.end) + 1, column.times.length - 1);
    const dense = last - first > (frame.right - frame.left) * DENSE_POINTS_PER_PX;
    context.strokeStyle = themeColor(color);
    context.lineWidth = LINE_PX;
    context.lineJoin = "round";
    context.beginPath();
    let started = false;
    let bucket = Number.NaN;
    let low = 0;
    let high = 0;
    for (let index = first; index <= last; index++) {
      const raw = column.values[index];
      const value = raw === undefined ? null : numericValue(raw);
      if (value === null) {
        continue;
      }
      const x = frame.x(column.times[index] ?? 0);
      const at = y(value);
      if (!started) {
        context.moveTo(x, at);
        started = true;
        bucket = Math.round(x);
        low = at;
        high = at;
        continue;
      }
      if (dense && Math.round(x) === bucket) {
        low = Math.min(low, at);
        high = Math.max(high, at);
        continue;
      }
      if (dense) {
        context.lineTo(bucket, low);
        context.lineTo(bucket, high);
        bucket = Math.round(x);
        low = at;
        high = at;
      }
      context.lineTo(x, at);
    }
    context.stroke();
  }
}
