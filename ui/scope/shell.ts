import { h, icon, iconButton } from "../shared/dom";
import {
  appendView,
  closeView,
  dockView,
  type DockZone,
  findView,
  type Layout,
  moveTab,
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

interface PoppedOut {
  readonly window: Window;
  readonly view: ScopeView;
  pane: ViewPane;
}

type Dragging =
  | { readonly kind: "pane"; readonly pane: ViewPane }
  | { readonly kind: "tab"; readonly index: number };

export type WatchWindow = (target: Window) => void;

const TAB_NAME_PREFIX = "Tab ";
const MIN_SIZE_FRACTION = 0.05;
const EDGE_FRACTION = 0.25;
const ENTER_KEY = "Enter";
const ESCAPE_KEY = "Escape";
const ACTIVATE_KEY = "Enter";
const CLOSE_KEY = "Delete";
const DRAG_TYPE = "application/x-bromine-scope";
const MOVE_EFFECT = "move";
const DROP_CLASS = "scope-drop";
const TAB_DROP_BEFORE = "drop-before";
const TAB_DROP_AFTER = "drop-after";
const TAB_DROP_INTO = "drop-into";
const POPUP_FEATURES = "popup,width=900,height=600";
const POPUP_TITLE_SUFFIX = " - Bromine Scope";
const STYLESHEET_SELECTOR = 'link[rel="stylesheet"]';

function zoneAt(element: HTMLElement, event: DragEvent): DockZone {
  const rect = element.getBoundingClientRect();
  const x = (event.clientX - rect.left) / rect.width;
  const y = (event.clientY - rect.top) / rect.height;
  const edges: [DockZone, number][] = [
    ["left", x],
    ["right", 1 - x],
    ["top", y],
    ["bottom", 1 - y],
  ];
  const [nearest] = edges.sort((a, b) => a[1] - b[1]);
  return nearest && nearest[1] < EDGE_FRACTION ? nearest[0] : "center";
}

export class ScopeShell {
  readonly element: HTMLElement;
  private readonly tabList = h("div", { class: "scope-tab-list", attrs: { role: "tablist" } });
  private readonly tabs = h("div", { class: "scope-tabs" }, this.tabList);
  private readonly body = h("div", { class: "scope-tab-body" });
  private readonly mounted = new Map<string, Mounted>();
  private readonly poppedOut = new Map<string, PoppedOut>();
  private dragging: Dragging | undefined;
  private current: Layout;

  constructor(
    private readonly context: ViewContext,
    layout: Layout,
    private readonly changed: (layout: Layout) => void,
    private readonly watch: WatchWindow,
  ) {
    this.current = layout;
    this.element = h("div", { class: "scope-shell" }, this.tabs, this.body);
    window.addEventListener("pagehide", () => {
      for (const popped of this.poppedOut.values()) {
        popped.window.close();
      }
    });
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
        {
          class: index === active ? "scope-tab active" : "scope-tab",
          attrs: { role: "none", draggable: "true", title: "Drag to reorder" },
        },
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
      this.makeTabDraggable(element, index);
      return element;
    });
    const add = iconButton("add", "New tab", () => {
      this.addTab();
    });
    this.tabList.replaceChildren(...buttons);
    this.tabs.replaceChildren(this.tabList, add);
  }

  private makeTabDraggable(element: HTMLElement, index: number): void {
    const clear = (): void => {
      element.classList.remove(TAB_DROP_BEFORE, TAB_DROP_AFTER, TAB_DROP_INTO);
    };
    element.addEventListener("dragstart", (event) => {
      this.startDrag(event, { kind: "tab", index });
    });
    element.addEventListener("dragend", () => {
      this.endDrag();
    });
    element.addEventListener("dragover", (event) => {
      const dragging = this.dragging;
      if (!dragging) {
        return;
      }
      event.preventDefault();
      clear();
      if (dragging.kind === "pane") {
        element.classList.add(TAB_DROP_INTO);
        return;
      }
      const rect = element.getBoundingClientRect();
      const after = event.clientX > rect.left + rect.width / 2;
      element.classList.add(after ? TAB_DROP_AFTER : TAB_DROP_BEFORE);
    });
    element.addEventListener("dragleave", clear);
    element.addEventListener("drop", (event) => {
      const dragging = this.dragging;
      clear();
      if (!dragging) {
        return;
      }
      event.preventDefault();
      if (dragging.kind === "pane") {
        this.movePaneToTab(dragging.pane, index);
        return;
      }
      const rect = element.getBoundingClientRect();
      const after = event.clientX > rect.left + rect.width / 2;
      this.update(moveTab(this.current, dragging.index, after ? index + 1 : index));
    });
  }

  private startDrag(event: DragEvent, dragging: Dragging): void {
    this.dragging = dragging;
    if (event.dataTransfer) {
      event.dataTransfer.effectAllowed = MOVE_EFFECT;
      event.dataTransfer.setData(DRAG_TYPE, dragging.kind);
    }
    this.element.classList.add("dragging");
  }

  private endDrag(): void {
    this.dragging = undefined;
    this.element.classList.remove("dragging");
    for (const indicator of this.element.querySelectorAll(`.${DROP_CLASS}`)) {
      indicator.remove();
    }
  }

  private movePaneToTab(pane: ViewPane, index: number): void {
    const active = this.activeTab();
    if (index === active) {
      return;
    }
    const target = this.current.tabs[index];
    const source = this.current.tabs[active];
    if (!target || !source) {
      return;
    }
    const remaining = closeView(source.root, pane.id);
    const moved = { ...target, root: appendView(target.root, pane) };
    const tabs = this.current.tabs
      .map((tab, at) => {
        if (at === index) {
          return moved;
        }
        if (at === active) {
          return remaining ? { ...tab, root: remaining } : null;
        }
        return tab;
      })
      .filter((tab) => tab !== null);
    this.update({ tabs, active: tabs.indexOf(moved) });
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

  private createMounted(pane: ViewPane, save: (settings: unknown) => void): Mounted {
    const saved = { settings: pane.settings };
    const view = createView(pane.kind, this.context, {
      value: pane.settings,
      save: (settings) => {
        saved.settings = settings;
        save(settings);
      },
    });
    return { kind: pane.kind, view, saved };
  }

  private mount(pane: ViewPane): ScopeView {
    const existing = this.mounted.get(pane.id);
    if (existing?.kind === pane.kind && existing.saved.settings === pane.settings) {
      return existing.view;
    }
    existing?.view.dispose();
    const mounted = this.createMounted(pane, (settings) => {
      this.saveSettings(pane.id, settings);
    });
    this.mounted.set(pane.id, mounted);
    return mounted.view;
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
    const popOut = this.context.host.canOpenWindows
      ? iconButton(
          "link-external",
          "Open in a new window",
          () => {
            this.popOut(pane);
          },
          single,
        )
      : null;
    const grip = h(
      "span",
      { class: "scope-pane-grip", attrs: { title: "Drag to move this view" } },
      icon("gripper"),
    );
    const header = h(
      "div",
      { class: "scope-pane-header", attrs: { draggable: String(!single) } },
      grip,
      icon(VIEW_INFO[pane.kind].icon),
      select,
      h("span", { class: "scope-pane-spacer" }),
      iconButton("split-horizontal", "Split right", split("row")),
      iconButton("split-vertical", "Split down", split("column")),
      popOut,
      close,
    );
    header.addEventListener("dragstart", (event) => {
      if (single) {
        event.preventDefault();
        return;
      }
      const root = this.root();
      const current = root ? findView(root, pane.id) : undefined;
      if (current) {
        this.startDrag(event, { kind: "pane", pane: current });
      }
    });
    header.addEventListener("dragend", () => {
      this.endDrag();
    });
    const body = h("div", { class: "scope-pane-body" }, this.mount(pane).element);
    const element = h("div", { class: "scope-pane" }, header, body);
    this.makeDropTarget(element, body, pane);
    return element;
  }

  private makeDropTarget(element: HTMLElement, body: HTMLElement, pane: ViewPane): void {
    const indicator = h("div", { class: DROP_CLASS });
    const hide = (): void => {
      indicator.remove();
    };
    element.addEventListener("dragover", (event) => {
      const dragging = this.dragging;
      if (dragging?.kind !== "pane" || dragging.pane.id === pane.id) {
        return;
      }
      event.preventDefault();
      if (event.dataTransfer) {
        event.dataTransfer.dropEffect = MOVE_EFFECT;
      }
      indicator.className = `${DROP_CLASS} ${zoneAt(element, event)}`;
      if (!indicator.isConnected) {
        body.append(indicator);
      }
    });
    element.addEventListener("dragleave", (event) => {
      if (!(event.relatedTarget instanceof Node) || !element.contains(event.relatedTarget)) {
        hide();
      }
    });
    element.addEventListener("drop", (event) => {
      const dragging = this.dragging;
      hide();
      if (dragging?.kind !== "pane" || dragging.pane.id === pane.id) {
        return;
      }
      event.preventDefault();
      const root = this.root();
      if (root) {
        this.setRoot(dockView(root, dragging.pane, pane.id, zoneAt(element, event)));
      }
    });
  }

  private popOut(pane: ViewPane): void {
    const root = this.root();
    const remaining = root ? closeView(root, pane.id) : null;
    if (!remaining) {
      return;
    }
    const child = window.open("", "", POPUP_FEATURES);
    if (!child) {
      return;
    }
    const document = child.document;
    document.title = `${VIEW_INFO[pane.kind].label}${POPUP_TITLE_SUFFIX}`;
    for (const link of window.document.querySelectorAll<HTMLLinkElement>(STYLESHEET_SELECTOR)) {
      const copy = document.createElement("link");
      copy.rel = "stylesheet";
      copy.href = link.href;
      document.head.append(copy);
    }
    document.documentElement.style.cssText = window.document.documentElement.style.cssText;
    document.body.className = window.document.body.className;
    document.body.style.cssText = window.document.body.style.cssText;
    this.mounted.get(pane.id)?.view.dispose();
    this.mounted.delete(pane.id);
    const popped: PoppedOut = {
      window: child,
      pane,
      view: this.createMounted(pane, (settings) => {
        popped.pane = { ...popped.pane, settings };
      }).view,
    };
    const frame = document.createElement("div");
    frame.className = "app";
    frame.append(document.adoptNode(popped.view.element));
    document.body.append(frame);
    this.poppedOut.set(pane.id, popped);
    this.watch(child);
    child.addEventListener("pagehide", () => {
      this.dockBack(pane.id);
    });
    this.setRoot(remaining);
  }

  private dockBack(id: string): void {
    const popped = this.poppedOut.get(id);
    if (!popped) {
      return;
    }
    this.poppedOut.delete(id);
    popped.view.dispose();
    const root = this.root();
    if (root) {
      this.setRoot(appendView(root, popped.pane));
    }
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
