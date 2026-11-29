import { h } from "../../shared/dom";
import { formatTime } from "../format";
import { LOG_LEVELS, type LogLevel, type LogRecord } from "../model";
import { isRecord, readChoice } from "../read";
import type { ScopeView, ViewContext, ViewSettings } from "../views";

const ROW_PX = 20;
const OVERSCAN_ROWS = 10;
const BOTTOM_SLOP_PX = 4;
const ALL_TAGS = "";
const NO_TAG_LABEL = "(no tag)";
const UNTAGGED = "\u0000";
const EMPTY_TEXT = "No log records yet";
const TRUNCATED_MARK = " ...";

const LEVEL_LABELS: Readonly<Record<LogLevel, string>> = {
  debug: "Debug",
  info: "Info",
  warn: "Warn",
  error: "Error",
};

interface Filters {
  readonly level: LogLevel;
  readonly tag: string;
  readonly text: string;
}

function readFilters(value: unknown): Filters {
  if (!isRecord(value)) {
    return { level: "debug", tag: ALL_TAGS, text: "" };
  }
  return {
    level: readChoice(value.level, LOG_LEVELS, "debug"),
    tag: typeof value.tag === "string" ? value.tag : ALL_TAGS,
    text: typeof value.text === "string" ? value.text : "",
  };
}

export class ConsoleView implements ScopeView {
  readonly element: HTMLElement;
  private readonly levelSelect = h("select", { class: "dropdown", title: "Lowest level shown" });
  private readonly tagSelect = h("select", { class: "dropdown", title: "Tag" });
  private readonly textInput = h("input", {
    class: "input",
    attrs: { placeholder: "Filter", "aria-label": "Filter records" },
  });
  private readonly scroll = h("div", { class: "scope-console-scroll" });
  private readonly spacer = h("div", { class: "scope-console-spacer" });
  private readonly empty = h("div", { class: "scope-console-empty muted" }, EMPTY_TEXT);
  private filters: Filters;
  private shown: number[] = [];
  private seen = 0;
  private lastSeen: LogRecord | undefined;
  private readonly tags = new Set<string>();
  private tagCount = -1;
  private atBottom = true;
  private highlighted = -1;
  private readonly cleanup: (() => void)[] = [];

  constructor(
    private readonly context: ViewContext,
    private readonly settings: ViewSettings,
  ) {
    this.filters = readFilters(settings.value);
    for (const level of LOG_LEVELS) {
      this.levelSelect.append(h("option", { attrs: { value: level } }, LEVEL_LABELS[level]));
    }
    this.levelSelect.value = this.filters.level;
    this.textInput.value = this.filters.text;
    this.levelSelect.addEventListener("change", () => {
      this.setFilters({
        ...this.filters,
        level: readChoice(this.levelSelect.value, LOG_LEVELS, "debug"),
      });
    });
    this.tagSelect.addEventListener("change", () => {
      this.setFilters({ ...this.filters, tag: this.tagSelect.value });
    });
    this.textInput.addEventListener("input", () => {
      this.setFilters({ ...this.filters, text: this.textInput.value });
    });
    this.scroll.append(this.spacer, this.empty);
    this.spacer.addEventListener("pointerdown", (event) => {
      const row = event.target instanceof Element ? event.target.closest(".scope-record") : null;
      const time = row instanceof HTMLElement ? Number(row.dataset.time) : Number.NaN;
      if (Number.isFinite(time)) {
        this.context.cursor.set(time);
      }
    });
    this.scroll.addEventListener("scroll", () => {
      this.atBottom =
        this.scroll.scrollTop + this.scroll.clientHeight >=
        this.scroll.scrollHeight - BOTTOM_SLOP_PX;
      this.renderRows();
    });
    this.element = h(
      "div",
      { class: "scope-view" },
      h("div", { class: "scope-view-toolbar" }, this.levelSelect, this.tagSelect, this.textInput),
      this.scroll,
    );
    const resize = new ResizeObserver(() => {
      this.renderRows();
    });
    resize.observe(this.scroll);
    this.cleanup.push(
      () => {
        resize.disconnect();
      },
      context.data.onChange(() => {
        this.update();
      }),
      context.cursor.onChange(() => {
        this.revealCursor();
      }),
    );
    this.update();
  }

  dispose(): void {
    for (const dispose of this.cleanup.splice(0)) {
      dispose();
    }
  }

  private setFilters(filters: Filters): void {
    this.filters = filters;
    this.settings.save(filters);
    this.seen = 0;
    this.lastSeen = undefined;
    this.update();
  }

  private matches(record: LogRecord): boolean {
    const filters = this.filters;
    if (LOG_LEVELS.indexOf(record.level) < LOG_LEVELS.indexOf(filters.level)) {
      return false;
    }
    if (filters.tag !== ALL_TAGS && (record.tag === "" ? UNTAGGED : record.tag) !== filters.tag) {
      return false;
    }
    const text = filters.text.trim().toLowerCase();
    return text === "" || record.text.toLowerCase().includes(text);
  }

  private update(): void {
    const records = this.context.data.records;
    const appended =
      this.seen > 0 && this.seen <= records.length && records[this.seen - 1] === this.lastSeen;
    if (!appended) {
      this.shown = [];
      this.seen = 0;
      this.tags.clear();
    }
    for (let index = this.seen; index < records.length; index++) {
      const record = records[index];
      if (!record) {
        continue;
      }
      this.tags.add(record.tag === "" ? UNTAGGED : record.tag);
      if (this.matches(record)) {
        this.shown.push(index);
      }
    }
    this.seen = records.length;
    this.lastSeen = records[records.length - 1];
    this.fillTags();
    this.spacer.style.height = `${String(this.shown.length * ROW_PX)}px`;
    this.empty.hidden = records.length > 0;
    if (this.atBottom && this.context.cursor.time === null) {
      this.scroll.scrollTop = this.scroll.scrollHeight;
    }
    this.highlighted = this.cursorRow();
    this.renderRows();
  }

  private fillTags(): void {
    if (this.tags.size === this.tagCount) {
      return;
    }
    this.tagCount = this.tags.size;
    const tags = [...this.tags].sort((a, b) => a.localeCompare(b));
    if (this.filters.tag !== ALL_TAGS && !this.tags.has(this.filters.tag)) {
      tags.unshift(this.filters.tag);
    }
    this.tagSelect.replaceChildren(
      h("option", { attrs: { value: ALL_TAGS } }, "All tags"),
      ...tags.map((tag) =>
        h("option", { attrs: { value: tag } }, tag === UNTAGGED ? NO_TAG_LABEL : tag),
      ),
    );
    this.tagSelect.value = this.filters.tag;
  }

  private cursorRow(): number {
    const time = this.context.cursor.time;
    if (time === null) {
      return -1;
    }
    const records = this.context.data.records;
    let low = 0;
    let high = this.shown.length;
    while (low < high) {
      const middle = (low + high) >>> 1;
      const record = records[this.shown[middle] ?? 0];
      if (record && record.time <= time) {
        low = middle + 1;
      } else {
        high = middle;
      }
    }
    return low - 1;
  }

  private revealCursor(): void {
    this.highlighted = this.cursorRow();
    if (this.highlighted >= 0) {
      const top = this.highlighted * ROW_PX;
      const view = this.scroll.clientHeight;
      if (top < this.scroll.scrollTop || top + ROW_PX > this.scroll.scrollTop + view) {
        this.scroll.scrollTop = top - view / 2;
      }
    }
    this.renderRows();
  }

  private renderRows(): void {
    const records = this.context.data.records;
    const first = Math.max(Math.floor(this.scroll.scrollTop / ROW_PX) - OVERSCAN_ROWS, 0);
    const count = Math.ceil(this.scroll.clientHeight / ROW_PX) + OVERSCAN_ROWS * 2;
    const last = Math.min(first + count, this.shown.length);
    const rows: HTMLElement[] = [];
    for (let row = first; row < last; row++) {
      const record = records[this.shown[row] ?? -1];
      if (record) {
        rows.push(this.renderRecord(record, row));
      }
    }
    this.spacer.replaceChildren(...rows);
  }

  private renderRecord(record: LogRecord, row: number): HTMLElement {
    const source = record.source ? `${record.source.file}:${String(record.source.line)}` : "";
    const element = h(
      "div",
      {
        class: `scope-record level-${record.level}${row === this.highlighted ? " current" : ""}`,
        title: source,
      },
      h("span", { class: "scope-record-time" }, formatTime(record.time)),
      h("span", { class: "scope-record-level" }, LEVEL_LABELS[record.level]),
      h("span", { class: "scope-record-tag" }, record.tag),
      h(
        "span",
        { class: "scope-record-text" },
        record.truncated ? `${record.text}${TRUNCATED_MARK}` : record.text,
      ),
      h("span", { class: "scope-record-source muted" }, source),
    );
    element.style.top = `${String(row * ROW_PX)}px`;
    element.dataset.time = String(record.time);
    return element;
  }
}
