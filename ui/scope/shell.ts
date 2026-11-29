import { h, icon, iconButton } from "../shared/dom";
import {
  closeView,
  type Layout,
  newTab,
  type Pane,
  setKind,
  setSettings,
  setSizes,
  splitView,
  type SplitPane,
  VIEW_KINDS,
  type ViewKind,
  type ViewPane,
  viewsOf,
} from "./layout";
import { createView, type ScopeView, VIEW_INFO, type ViewContext } from "./views";

interface Mounted {
  readonly kind: ViewKind;
  readonly view: ScopeView;
  readonly saved: { settings: unknown };
}

const TAB_NAME_PREFIX = "Tab ";
const MIN_SIZE_FRACTION = 0.05;
const ENTER_KEY = "Enter";
const ESCAPE_KEY = "Escape";
const ACTIVATE_KEY = "Enter";
const CLOSE_KEY = "Delete";

export class ScopeShell {
  readonly element: HTMLElement;
  private readonly tabList = h("div", { class: "scope-tab-list", attrs: { role: "tablist" } });
  private readonly tabs = h("div", { class: "scope-tabs" }, this.tabList);
  private readonly body = h("div", { class: "scope-tab-body" });
  private readonly mounted = new Map<string, Mounted>();
  private current: Layout;

  constructor(
    private readonly context: ViewContext,
    layout: Layout,
    private readonly changed: (layout: Layout) => void,
  ) {
    this.current = layout;
    this.element = h("div", { class: "scope-shell" }, this.tabs, this.body);
    this.render();
  }

  get layout(): Layout {
    return this.current;
  }

  setLayout(layout: Layout): void {
    this.update(layout);
  }

  private update(layout: Layout): void {
    this.current = layout;
    this.render();
    this.changed(layout);
  }

  private activeTab(): number {
    return Math.min(this.current.active, this.current.tabs.length - 1);
  }

  private setRoot(root: Pane): void {
    const active = this.activeTab();
    const tabs = this.current.tabs.map((tab, index) => (index === active ? { ...tab, root } : tab));
    this.update({ ...this.current, tabs });
  }

  private render(): void {
    this.renderTabs();
    const tab = this.current.tabs[this.activeTab()];
    if (!tab) {
      this.body.replaceChildren();
      return;
    }
    const keep = new Set(viewsOf(tab.root).map((pane) => pane.id));
    for (const [id, mounted] of this.mounted) {
      if (!keep.has(id)) {
        mounted.view.dispose();
        this.mounted.delete(id);
      }
    }
    const single = tab.root.type === "view";
    this.body.replaceChildren(this.renderPane(tab.root, single));
  }

  private renderTabs(): void {
    const active = this.activeTab();
    const closable = this.current.tabs.length > 1;
    const buttons = this.current.tabs.map((tab, index) => {
      const label = h(
        "span",
        {
          class: "scope-tab-label",
          attrs: { role: "tab", "aria-selected": String(index === active), tabindex: "0" },
        },
        tab.name,
      );
      const element = h(
        "div",
        { class: index === active ? "scope-tab active" : "scope-tab", attrs: { role: "none" } },
        label,
      );
      const activate = (): void => {
        if (index !== this.activeTab()) {
          this.update({ ...this.current, active: index });
        }
      };
      element.addEventListener("click", activate);
      label.addEventListener("keydown", (event) => {
        if (event.key === ACTIVATE_KEY) {
          activate();
        } else if (event.key === CLOSE_KEY && closable) {
          this.closeTab(index);
        }
      });
      if (closable) {
        label.setAttribute("aria-keyshortcuts", CLOSE_KEY);
      }
      element.addEventListener("dblclick", () => {
        this.rename(index, label);
      });
      if (closable) {
        const close = iconButton("close", `Close ${tab.name} (${CLOSE_KEY})`, () => {
          this.closeTab(index);
        });
        close.setAttribute("aria-hidden", "true");
        close.tabIndex = -1;
        element.append(close);
      }
      return element;
    });
    const add = iconButton("add", "New tab", () => {
      this.addTab();
    });
    this.tabList.replaceChildren(...buttons);
    this.tabs.replaceChildren(this.tabList, add);
  }

  private rename(index: number, label: HTMLElement): void {
    const tab = this.current.tabs[index];
    if (!tab) {
      return;
    }
    const input = h("input", { class: "input scope-tab-input", attrs: { value: tab.name } });
    let done = false;
    const finish = (save: boolean): void => {
      if (done) {
        return;
      }
      done = true;
      const name = input.value.trim();
      if (save && name !== "" && name !== tab.name) {
        const tabs = this.current.tabs.map((each, at) => (at === index ? { ...each, name } : each));
        this.update({ ...this.current, tabs });
      } else {
        this.renderTabs();
      }
    };
    input.addEventListener("keydown", (event) => {
      if (event.key === ENTER_KEY) {
        finish(true);
      } else if (event.key === ESCAPE_KEY) {
        finish(false);
      }
    });
    input.addEventListener("blur", () => {
      finish(true);
    });
    input.addEventListener("click", (event) => {
      event.stopPropagation();
    });
    label.replaceWith(input);
    input.focus();
    input.select();
  }

  private addTab(): void {
    const names = new Set(this.current.tabs.map((tab) => tab.name));
    let number = this.current.tabs.length + 1;
    while (names.has(`${TAB_NAME_PREFIX}${String(number)}`)) {
      number++;
    }
    const tabs = [...this.current.tabs, newTab(`${TAB_NAME_PREFIX}${String(number)}`)];
    this.update({ tabs, active: tabs.length - 1 });
  }

  private closeTab(index: number): void {
    const tabs = this.current.tabs.filter((_, at) => at !== index);
    const active = this.activeTab();
    const next = active > index || active === tabs.length ? active - 1 : active;
    this.update({ tabs, active: Math.max(next, 0) });
  }

  private renderPane(pane: Pane, single: boolean): HTMLElement {
    return pane.type === "view" ? this.renderView(pane, single) : this.renderSplit(pane);
  }

  private mount(pane: ViewPane): ScopeView {
    const existing = this.mounted.get(pane.id);
    if (existing?.kind === pane.kind && existing.saved.settings === pane.settings) {
      return existing.view;
    }
    existing?.view.dispose();
    const saved = { settings: pane.settings };
    const view = createView(pane.kind, this.context, {
      value: pane.settings,
      save: (settings) => {
        saved.settings = settings;
        this.saveSettings(pane.id, settings);
      },
    });
    this.mounted.set(pane.id, { kind: pane.kind, view, saved });
    return view;
  }

  private saveSettings(id: string, settings: unknown): void {
    const root = this.root();
    if (!root) {
      return;
    }
    const active = this.activeTab();
    const updated = setSettings(root, id, settings);
    const tabs = this.current.tabs.map((tab, index) =>
      index === active ? { ...tab, root: updated } : tab,
    );
    this.current = { ...this.current, tabs };
    this.changed(this.current);
  }

  private root(): Pane | undefined {
    return this.current.tabs[this.activeTab()]?.root;
  }

  private renderView(pane: ViewPane, single: boolean): HTMLElement {
    const select = h("select", { class: "dropdown scope-view-select", title: "View" });
    for (const kind of VIEW_KINDS) {
      const option = h("option", { attrs: { value: kind } }, VIEW_INFO[kind].label);
      option.selected = kind === pane.kind;
      select.append(option);
    }
    select.addEventListener("change", () => {
      const kind = VIEW_KINDS.find((each) => each === select.value);
      const root = this.root();
      if (kind && root) {
        this.setRoot(setKind(root, pane.id, kind));
      }
    });
    const split = (direction: "row" | "column") => () => {
      const root = this.root();
      if (root) {
        this.setRoot(splitView(root, pane.id, direction));
      }
    };
    const close = iconButton(
      "close",
      "Close view",
      () => {
        const root = this.root();
        const remaining = root ? closeView(root, pane.id) : null;
        if (remaining) {
          this.setRoot(remaining);
        }
      },
      single,
    );
    const header = h(
      "div",
      { class: "scope-pane-header" },
      icon(VIEW_INFO[pane.kind].icon),
      select,
      h("span", { class: "scope-pane-spacer" }),
      iconButton("split-horizontal", "Split right", split("row")),
      iconButton("split-vertical", "Split down", split("column")),
      close,
    );
    const body = h("div", { class: "scope-pane-body" }, this.mount(pane).element);
    return h("div", { class: "scope-pane" }, header, body);
  }

  private renderSplit(pane: SplitPane): HTMLElement {
    const element = h("div", { class: `scope-split ${pane.direction}` });
    const cells = pane.children.map((child, index) => {
      const cell = h("div", { class: "scope-cell" }, this.renderPane(child, false));
      cell.style.flex = `${String(pane.sizes[index] ?? 1)} 1 0`;
      return cell;
    });
    cells.forEach((cell, index) => {
      if (index > 0) {
        element.append(this.divider(pane, cells, index));
      }
      element.append(cell);
    });
    return element;
  }

  private divider(pane: SplitPane, cells: readonly HTMLElement[], index: number): HTMLElement {
    const divider = h("div", { class: "scope-divider" });
    const horizontal = pane.direction === "row";
    divider.addEventListener("pointerdown", (event) => {
      const before = cells[index - 1];
      const after = cells[index];
      if (!before || !after) {
        return;
      }
      event.preventDefault();
      divider.setPointerCapture(event.pointerId);
      const sizes = [...pane.sizes];
      const pair = (sizes[index - 1] ?? 1) + (sizes[index] ?? 1);
      const extent = (cell: HTMLElement): number =>
        horizontal ? cell.getBoundingClientRect().width : cell.getBoundingClientRect().height;
      const pixels = extent(before) + extent(after);
      const start = horizontal ? event.clientX : event.clientY;
      const startBefore = extent(before);
      const move = (moveEvent: PointerEvent): void => {
        const offset = (horizontal ? moveEvent.clientX : moveEvent.clientY) - start;
        const fraction = Math.min(
          Math.max((startBefore + offset) / pixels, MIN_SIZE_FRACTION),
          1 - MIN_SIZE_FRACTION,
        );
        sizes[index - 1] = pair * fraction;
        sizes[index] = pair * (1 - fraction);
        before.style.flex = `${String(sizes[index - 1])} 1 0`;
        after.style.flex = `${String(sizes[index])} 1 0`;
      };
      const end = (): void => {
        divider.removeEventListener("pointermove", move);
        divider.removeEventListener("pointerup", end);
        divider.removeEventListener("pointercancel", end);
        const root = this.root();
        if (root) {
          this.setRoot(setSizes(root, pane.id, sizes));
        }
      };
      divider.addEventListener("pointermove", move);
      divider.addEventListener("pointerup", end);
      divider.addEventListener("pointercancel", end);
    });
    return divider;
  }
}
