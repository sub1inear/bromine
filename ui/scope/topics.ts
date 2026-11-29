import { h } from "../shared/dom";
import type { ScopeData } from "./data";
import type { TopicKind } from "./model";

export interface TopicSelectOptions {
  readonly kinds: readonly TopicKind[];
  readonly placeholder: string;
  readonly hidden?: () => ReadonlySet<string>;
  readonly selected?: () => string | null;
  readonly pick: (name: string) => void;
}

const NO_TOPIC = "";

export class TopicSelect {
  readonly element = h("select", { class: "dropdown scope-topic-select" });
  private version = -1;
  private readonly stop: () => void;

  constructor(
    private readonly data: ScopeData,
    private readonly options: TopicSelectOptions,
  ) {
    this.element.title = options.placeholder;
    this.element.setAttribute("aria-label", options.placeholder);
    this.element.addEventListener("change", () => {
      const name = this.element.value;
      if (name !== NO_TOPIC) {
        options.pick(name);
      }
      this.fill();
    });
    this.stop = data.onChange(() => {
      if (this.version !== data.topicsVersion) {
        this.fill();
      }
    });
    this.fill();
  }

  fill(): void {
    this.version = this.data.topicsVersion;
    const hidden = this.options.hidden?.() ?? new Set<string>();
    const selected = this.options.selected?.() ?? null;
    const names = this.data.topics
      .filter((topic) => this.options.kinds.includes(topic.kind) && !hidden.has(topic.name))
      .map((topic) => topic.name)
      .sort((a, b) => a.localeCompare(b));
    if (selected !== null && !names.includes(selected)) {
      names.unshift(selected);
    }
    const placeholder = h("option", { attrs: { value: NO_TOPIC } }, this.options.placeholder);
    this.element.replaceChildren(
      placeholder,
      ...names.map((name) => h("option", { attrs: { value: name } }, name)),
    );
    this.element.value = selected ?? NO_TOPIC;
    this.element.disabled = names.length === 0;
  }

  dispose(): void {
    this.stop();
  }
}
