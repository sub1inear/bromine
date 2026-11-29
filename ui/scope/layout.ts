import { isRecord } from "./read";

export const VIEW_KINDS = [
  "field",
  "graph",
  "table",
  "console",
  "devices",
  "statistics",
  "timeline",
] as const;

export type ViewKind = (typeof VIEW_KINDS)[number];
export type Direction = "row" | "column";

export interface ViewPane {
  readonly type: "view";
  readonly id: string;
  readonly kind: ViewKind;
  readonly settings?: unknown;
}

export interface SplitPane {
  readonly type: "split";
  readonly id: string;
  readonly direction: Direction;
  readonly children: readonly Pane[];
  readonly sizes: readonly number[];
}

export type Pane = ViewPane | SplitPane;

export interface Tab {
  readonly name: string;
  readonly root: Pane;
}

export interface Layout {
  readonly tabs: readonly Tab[];
  readonly active: number;
}

const NEW_TAB_KIND: ViewKind = "graph";
const DEFAULT_TAB_NAME = "Overview";
const EQUAL_SIZE = 1;

export function newId(): string {
  return crypto.randomUUID();
}

export function viewPane(kind: ViewKind): ViewPane {
  return { type: "view", id: newId(), kind };
}

function copyView(pane: ViewPane): ViewPane {
  const copy = viewPane(pane.kind);
  return pane.settings === undefined ? copy : { ...copy, settings: pane.settings };
}

function splitPane(direction: Direction, children: readonly Pane[]): SplitPane {
  return {
    type: "split",
    id: newId(),
    direction,
    children,
    sizes: children.map(() => EQUAL_SIZE),
  };
}

export function defaultLayout(): Layout {
  return {
    tabs: [
      {
        name: DEFAULT_TAB_NAME,
        root: splitPane("row", [
          viewPane("field"),
          splitPane("column", [viewPane("graph"), viewPane("console")]),
        ]),
      },
    ],
    active: 0,
  };
}

export function newTab(name: string): Tab {
  return { name, root: viewPane(NEW_TAB_KIND) };
}

function mapPane(pane: Pane, change: (pane: Pane) => Pane | null): Pane | null {
  const changed = change(pane);
  if (changed !== pane || changed.type === "view") {
    return changed;
  }
  const children: Pane[] = [];
  const sizes: number[] = [];
  changed.children.forEach((child, index) => {
    const mapped = mapPane(child, change);
    if (mapped) {
      children.push(mapped);
      sizes.push(changed.sizes[index] ?? EQUAL_SIZE);
    }
  });
  const [only] = children;
  if (children.length === 1 && only) {
    return only;
  }
  return children.length === 0 ? null : { ...changed, children, sizes };
}

export function splitView(root: Pane, id: string, direction: Direction): Pane {
  const insert = (pane: SplitPane): Pane => {
    const index = pane.children.findIndex((child) => child.id === id);
    const target = pane.children[index];
    if (pane.direction !== direction || target?.type !== "view") {
      return pane;
    }
    const size = (pane.sizes[index] ?? EQUAL_SIZE) / 2;
    const children = [...pane.children];
    const sizes = [...pane.sizes];
    children.splice(index + 1, 0, copyView(target));
    sizes.splice(index, 1, size, size);
    return { ...pane, children, sizes };
  };
  let inserted = false;
  const mapped = mapPane(root, (pane) => {
    if (inserted) {
      return pane;
    }
    if (pane.type === "split" && pane.children.some((child) => child.id === id)) {
      const result = insert(pane);
      inserted = result !== pane;
      return result;
    }
    if (pane.type === "view" && pane.id === id) {
      inserted = true;
      return splitPane(direction, [pane, copyView(pane)]);
    }
    return pane;
  });
  return mapped ?? root;
}

export function closeView(root: Pane, id: string): Pane | null {
  return mapPane(root, (pane) => (pane.type === "view" && pane.id === id ? null : pane));
}

export function setKind(root: Pane, id: string, kind: ViewKind): Pane {
  return (
    mapPane(root, (pane) =>
      pane.type === "view" && pane.id === id && pane.kind !== kind
        ? { type: "view", id, kind }
        : pane,
    ) ?? root
  );
}

export function setSettings(root: Pane, id: string, settings: unknown): Pane {
  return (
    mapPane(root, (pane) =>
      pane.type === "view" && pane.id === id ? { ...pane, settings } : pane,
    ) ?? root
  );
}

export function setSizes(root: Pane, id: string, sizes: readonly number[]): Pane {
  return (
    mapPane(root, (pane) =>
      pane.type === "split" && pane.id === id ? { ...pane, sizes } : pane,
    ) ?? root
  );
}

export type DockZone = "left" | "right" | "top" | "bottom" | "center";

const ZONE_DIRECTION: Readonly<Record<Exclude<DockZone, "center">, Direction>> = {
  left: "row",
  right: "row",
  top: "column",
  bottom: "column",
};

export function findView(root: Pane, id: string): ViewPane | undefined {
  return viewsOf(root).find((pane) => pane.id === id);
}

export function dockView(root: Pane, moving: ViewPane, targetId: string, zone: DockZone): Pane {
  if (moving.id === targetId) {
    return root;
  }
  const target = findView(root, targetId);
  if (!target) {
    return root;
  }
  if (zone === "center") {
    if (!findView(root, moving.id)) {
      return mapPane(root, (pane) => (pane.id === targetId ? moving : pane)) ?? root;
    }
    return (
      mapPane(root, (pane) => {
        if (pane.id === targetId) {
          return moving;
        }
        return pane.id === moving.id ? target : pane;
      }) ?? root
    );
  }
  const without = closeView(root, moving.id);
  if (!without) {
    return root;
  }
  const first = zone === "left" || zone === "top";
  return (
    mapPane(without, (pane) =>
      pane.id === targetId
        ? splitPane(ZONE_DIRECTION[zone], first ? [moving, pane] : [pane, moving])
        : pane,
    ) ?? root
  );
}

export function appendView(root: Pane, moving: ViewPane): Pane {
  return splitPane("row", [root, moving]);
}

export function moveTab(layout: Layout, from: number, to: number): Layout {
  const tab = layout.tabs[from];
  if (!tab || from === to) {
    return layout;
  }
  const tabs = layout.tabs.filter((_, index) => index !== from);
  const at = Math.min(Math.max(to > from ? to - 1 : to, 0), tabs.length);
  tabs.splice(at, 0, tab);
  const activeTab = layout.tabs[layout.active];
  const active = activeTab ? tabs.indexOf(activeTab) : 0;
  return { tabs, active: Math.max(active, 0) };
}

export function viewsOf(pane: Pane): ViewPane[] {
  return pane.type === "view" ? [pane] : pane.children.flatMap(viewsOf);
}

function isViewKind(value: unknown): value is ViewKind {
  return VIEW_KINDS.some((kind) => kind === value);
}

function readPane(value: unknown): Pane | null {
  if (!isRecord(value)) {
    return null;
  }
  const id = typeof value.id === "string" ? value.id : newId();
  if (value.type === "view") {
    if (!isViewKind(value.kind)) {
      return null;
    }
    const view: ViewPane = { type: "view", id, kind: value.kind };
    return value.settings === undefined ? view : { ...view, settings: value.settings };
  }
  const direction = value.direction;
  if (value.type !== "split" || (direction !== "row" && direction !== "column")) {
    return null;
  }
  const children = Array.isArray(value.children) ? value.children : [];
  const sizes = Array.isArray(value.sizes) ? value.sizes : [];
  const read: Pane[] = [];
  const readSizes: number[] = [];
  children.forEach((child: unknown, index) => {
    const pane = readPane(child);
    const size: unknown = sizes[index];
    if (pane) {
      read.push(pane);
      readSizes.push(typeof size === "number" && size > 0 ? size : EQUAL_SIZE);
    }
  });
  const [only] = read;
  if (read.length <= 1) {
    return only ?? null;
  }
  return { type: "split", id, direction, children: read, sizes: readSizes };
}

export function readLayout(value: unknown): Layout | null {
  if (!isRecord(value) || !Array.isArray(value.tabs)) {
    return null;
  }
  const tabs: Tab[] = [];
  for (const tab of value.tabs as unknown[]) {
    const root = isRecord(tab) ? readPane(tab.root) : null;
    if (isRecord(tab) && typeof tab.name === "string" && root) {
      tabs.push({ name: tab.name, root });
    }
  }
  if (tabs.length === 0) {
    return null;
  }
  const active = typeof value.active === "number" ? value.active : 0;
  return { tabs, active: Math.min(Math.max(Math.trunc(active), 0), tabs.length - 1) };
}

export function readLayouts(value: unknown): Map<string, Layout> {
  const layouts = new Map<string, Layout>();
  if (!isRecord(value)) {
    return layouts;
  }
  for (const [name, stored] of Object.entries(value)) {
    const layout = readLayout(stored);
    if (layout) {
      layouts.set(name, layout);
    }
  }
  return layouts;
}
