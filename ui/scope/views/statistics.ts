import { h } from "../../shared/dom";
import { onThemeChange, themeColor } from "../../shared/theme";
import { lastAtOrBefore } from "../data";
import { formatNumber, formatTick, formatTime, numericValue, tickStep, withUnit } from "../format";
import { isRecord, readNumber } from "../read";
import { TopicSelect } from "../topics";
import type { ScopeView, ViewContext, ViewSettings } from "../views";

interface Summary {
  readonly count: number;
  readonly min: number;
  readonly max: number;
  readonly mean: number;
  readonly median: number;
  readonly deviation: number;
  readonly values: readonly number[];
}

const DEFAULT_BINS = 20;
const MIN_BINS = 2;
const MAX_BINS = 200;
const MARGIN_PX = 8;
const AXIS_PX = 18;
const BAR_GAP_PX = 1;
const TICK_PX = 80;
const LABEL_GAP_PX = 4;
const FONT_SIZE_PX = 11;
const HALF = 2;
const NO_TOPIC_TEXT = "Pick a number or boolean topic";
const NO_SAMPLES_TEXT = "No samples in range";

function summarize(values: number[]): Summary | null {
  if (values.length === 0) {
    return null;
  }
  const sorted = [...values].sort((a, b) => a - b);
  const count = sorted.length;
  const mean = sorted.reduce((total, value) => total + value, 0) / count;
  const variance = sorted.reduce((total, value) => total + (value - mean) ** 2, 0) / count;
  const middle = Math.floor(count / HALF);
  const median =
    count % HALF === 0
      ? ((sorted[middle - 1] ?? 0) + (sorted[middle] ?? 0)) / HALF
      : (sorted[middle] ?? 0);
  return {
    count,
    min: sorted[0] ?? 0,
    max: sorted[count - 1] ?? 0,
    mean,
    median,
    deviation: Math.sqrt(variance),
    values: sorted,
  };
}

export class StatisticsView implements ScopeView {
  readonly element: HTMLElement;
  private readonly picker: TopicSelect;
  private readonly binsInput = h("input", {
    class: "input scope-number-input",
    attrs: {
      type: "number",
      min: String(MIN_BINS),
      max: String(MAX_BINS),
      "aria-label": "Histogram bins",
      title: "Histogram bins",
    },
  });
  private readonly range = h("span", { class: "muted" });
  private readonly summary = h("dl", { class: "scope-summary" });
  private readonly canvas = h("canvas", { class: "scope-plot-canvas" });
  private readonly plot = h("div", { class: "scope-plot" }, this.canvas);
  private topic: string | null;
  private bins: number;
  private current: Summary | null = null;
  private readonly cleanup: (() => void)[] = [];

  constructor(
    private readonly context: ViewContext,
    private readonly settings: ViewSettings,
  ) {
    const stored = isRecord(settings.value) ? settings.value : {};
    this.topic = typeof stored.topic === "string" ? stored.topic : null;
    this.bins = Math.round(readNumber(stored.bins, DEFAULT_BINS, MIN_BINS, MAX_BINS));
    this.binsInput.value = String(this.bins);
    this.picker = new TopicSelect(context.data, {
      kinds: ["number", "boolean"],
      placeholder: "Topic",
      selected: () => this.topic,
      pick: (name) => {
        this.topic = name;
        this.store();
      },
    });
    this.binsInput.addEventListener("change", () => {
      this.bins = Math.round(
        readNumber(Number(this.binsInput.value), this.bins, MIN_BINS, MAX_BINS),
      );
      this.binsInput.value = String(this.bins);
      this.store();
    });
    this.element = h(
      "div",
      { class: "scope-view" },
      h(
        "div",
        { class: "scope-view-toolbar" },
        this.picker.element,
        h("label", { class: "muted" }, "Bins"),
        this.binsInput,
        this.range,
      ),
      h("div", { class: "scope-statistics" }, this.summary, this.plot),
    );
    const resize = new ResizeObserver(() => {
      this.drawHistogram();
    });
    resize.observe(this.plot);
    const update = (): void => {
      this.update();
    };
    this.cleanup.push(
      () => {
        resize.disconnect();
      },
      onThemeChange(() => {
        this.drawHistogram();
      }),
      context.data.onChange(update),
      context.selection.onChange(update),
    );
    this.update();
  }

  dispose(): void {
    this.picker.dispose();
    for (const dispose of this.cleanup.splice(0)) {
      dispose();
    }
  }

  private store(): void {
    this.settings.save({ topic: this.topic, bins: this.bins });
    this.update();
  }

  private values(): number[] {
    const column = this.topic === null ? undefined : this.context.data.column(this.topic);
    if (!column) {
      return [];
    }
    const selection = this.context.selection.value;
    const first = selection ? lastAtOrBefore(column.times, selection.start) + 1 : 0;
    const last = selection ? lastAtOrBefore(column.times, selection.end) : column.times.length - 1;
    const values: number[] = [];
    for (let index = Math.max(first, 0); index <= last; index++) {
      const raw = column.values[index];
      const value = raw === undefined ? null : numericValue(raw);
      if (value !== null) {
        values.push(value);
      }
    }
    return values;
  }

  private update(): void {
    const selection = this.context.selection.value;
    this.range.textContent = selection
      ? `Selection ${formatTime(selection.start)} to ${formatTime(selection.end)}`
      : "Whole session. Shift-drag on a graph or the timeline to pick a range.";
    this.current = summarize(this.values());
    const unit = this.topic === null ? null : (this.context.data.topic(this.topic)?.unit ?? null);
    const summary = this.current;
    if (!summary) {
      this.summary.replaceChildren(
        h("div", { class: "muted" }, this.topic === null ? NO_TOPIC_TEXT : NO_SAMPLES_TEXT),
      );
    } else {
      const entry = (label: string, value: string): HTMLElement[] => [
        h("dt", {}, label),
        h("dd", {}, value),
      ];
      const measure = (value: number): string => withUnit(formatNumber(value), unit);
      this.summary.replaceChildren(
        ...entry("Samples", String(summary.count)),
        ...entry("Minimum", measure(summary.min)),
        ...entry("Maximum", measure(summary.max)),
        ...entry("Mean", measure(summary.mean)),
        ...entry("Median", measure(summary.median)),
        ...entry("Std. deviation", measure(summary.deviation)),
      );
    }
    this.drawHistogram();
  }

  private drawHistogram(): void {
    const ratio = devicePixelRatio;
    const width = this.plot.clientWidth;
    const height = this.plot.clientHeight;
    this.canvas.width = Math.round(width * ratio);
    this.canvas.height = Math.round(height * ratio);
    this.canvas.style.width = `${String(width)}px`;
    this.canvas.style.height = `${String(height)}px`;
    const context = this.canvas.getContext("2d");
    const summary = this.current;
    if (!context || !summary || width === 0 || height === 0) {
      return;
    }
    context.setTransform(ratio, 0, 0, ratio, 0, 0);
    const span = summary.max - summary.min;
    const bins = span === 0 ? 1 : this.bins;
    const counts = new Array<number>(bins).fill(0);
    for (const value of summary.values) {
      const bin =
        span === 0 ? 0 : Math.min(Math.floor(((value - summary.min) / span) * bins), bins - 1);
      counts[bin] = (counts[bin] ?? 0) + 1;
    }
    const tallest = Math.max(...counts);
    const left = MARGIN_PX;
    const right = width - MARGIN_PX;
    const top = MARGIN_PX;
    const bottom = height - AXIS_PX;
    const barWidth = (right - left) / bins;
    context.fillStyle = themeColor("charts-blue");
    counts.forEach((count, index) => {
      const barHeight = ((bottom - top) * count) / tallest;
      context.fillRect(
        left + index * barWidth,
        bottom - barHeight,
        Math.max(barWidth - BAR_GAP_PX, 1),
        barHeight,
      );
    });
    context.fillStyle = themeColor("descriptionForeground");
    context.font = `${String(FONT_SIZE_PX)}px ${getComputedStyle(this.plot).fontFamily}`;
    context.textAlign = "center";
    context.textBaseline = "top";
    const low = summary.min;
    const high = span === 0 ? summary.min + 1 : summary.max;
    const step = tickStep(high - low, (right - left) / TICK_PX);
    for (let index = Math.ceil(low / step); index * step <= high; index++) {
      const value = index * step;
      const x = left + ((value - low) / (high - low)) * (right - left);
      context.fillText(formatTick(value, step), x, bottom + LABEL_GAP_PX);
    }
  }
}
