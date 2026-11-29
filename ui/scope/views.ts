import type { HostBridge } from "../shared/bridge";
import { h, icon } from "../shared/dom";
import type { TimeCursor } from "./cursor";
import type { ViewKind } from "./layout";

export interface ViewContext {
  readonly host: HostBridge;
  readonly cursor: TimeCursor;
}

export interface ScopeView {
  readonly element: HTMLElement;
  dispose(): void;
}

export interface ViewInfo {
  readonly label: string;
  readonly icon: string;
}

export const VIEW_INFO: Readonly<Record<ViewKind, ViewInfo>> = {
  field: { label: "Field", icon: "map" },
  graph: { label: "Line graph", icon: "graph-line" },
  table: { label: "Table", icon: "table" },
  console: { label: "Console", icon: "terminal" },
  devices: { label: "Devices", icon: "circuit-board" },
  statistics: { label: "Statistics", icon: "graph" },
  timeline: { label: "Timeline", icon: "history" },
};

const NO_DATA = "No data yet";

export function createView(kind: ViewKind, context: ViewContext): ScopeView {
  const info = VIEW_INFO[kind];
  const time = h("span", { class: "muted" });
  const showTime = (value: number | null): void => {
    time.textContent = value === null ? "" : `${value.toFixed(3)} s`;
  };
  showTime(context.cursor.time);
  const stop = context.cursor.onChange(showTime);
  const element = h(
    "div",
    { class: "scope-empty" },
    icon(info.icon),
    h("span", {}, `${info.label}: ${NO_DATA}`),
    time,
  );
  return {
    element,
    dispose: stop,
  };
}
