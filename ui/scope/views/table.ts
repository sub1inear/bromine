import { h, iconButton } from "../../shared/dom";
import { formatTime, formatValue } from "../format";
import { TOPIC_KINDS } from "../model";
import { isRecord, readStrings } from "../read";
import { TopicSelect } from "../topics";
import type { ScopeView, ViewContext, ViewSettings } from "../views";

const EMPTY_TEXT = "No topics yet";
const ALL_TOPICS_TEXT = "Showing every topic. Add topics to pick which ones.";

export class TableView implements ScopeView {
  readonly element: HTMLElement;
  private readonly rows = h("tbody");
  private readonly note = h("span", { class: "muted" });
  private readonly picker: TopicSelect;
  private topics: string[];
  private shown: string | null = null;
  private readonly cells = new Map<string, { value: HTMLElement; time: HTMLElement }>();
  private readonly cleanup: (() => void)[] = [];

  constructor(
    private readonly context: ViewContext,
    private readonly settings: ViewSettings,
  ) {
    this.topics = isRecord(settings.value) ? readStrings(settings.value.topics) : [];
    this.picker = new TopicSelect(context.data, {
      kinds: TOPIC_KINDS,
      placeholder: "Add topic",
      hidden: () => new Set(this.topics),
      pick: (name) => {
        this.topics = [...this.topics, name];
        this.store();
      },
    });
    const table = h(
      "table",
      { class: "scope-table" },
      h(
        "thead",
        {},
        h("tr", {}, h("th", {}, "Topic"), h("th", {}, "Value"), h("th", {}, "Time"), h("th")),
      ),
      this.rows,
    );
    this.element = h(
      "div",
      { class: "scope-view" },
      h("div", { class: "scope-view-toolbar" }, this.picker.element, this.note),
      h("div", { class: "scope-view-scroll" }, table),
    );
    const render = (): void => {
      this.render();
    };
    this.cleanup.push(context.data.onChange(render), context.cursor.onChange(render));
    this.render();
  }

  dispose(): void {
    this.picker.dispose();
    for (const dispose of this.cleanup.splice(0)) {
      dispose();
    }
  }

  private store(): void {
    this.settings.save({ topics: this.topics });
    this.picker.fill();
    this.render();
  }

  private render(): void {
    const data = this.context.data;
    const time = this.context.cursor.time;
    const pinned = this.topics.length > 0;
    const names = pinned
      ? this.topics
      : data.topics.map((topic) => topic.name).sort((a, b) => a.localeCompare(b));
    this.note.textContent = pinned || names.length === 0 ? "" : ALL_TOPICS_TEXT;
    const key = JSON.stringify([pinned, names]);
    if (key !== this.shown) {
      this.shown = key;
      this.cells.clear();
      this.rows.replaceChildren(...this.buildRows(names, pinned));
    }
    for (const [name, cells] of this.cells) {
      const topic = data.topic(name);
      const sample = data.sampleAt(name, time);
      cells.value.textContent = topic && sample ? formatValue(topic, sample.value) : "";
      cells.time.textContent = sample ? formatTime(sample.time) : "";
    }
  }

  private buildRows(names: readonly string[], pinned: boolean): HTMLElement[] {
    if (names.length === 0) {
      return [h("tr", {}, h("td", { class: "muted", attrs: { colspan: "4" } }, EMPTY_TEXT))];
    }
    return names.map((name) => {
      const cells = { value: h("td"), time: h("td", { class: "muted" }) };
      this.cells.set(name, cells);
      const remove = pinned
        ? iconButton("close", `Remove ${name}`, () => {
            this.topics = this.topics.filter((each) => each !== name);
            this.store();
          })
        : null;
      return h("tr", {}, h("td", {}, name), cells.value, cells.time, h("td", {}, remove));
    });
  }
}
