import type { HostBridge } from "../shared/bridge";
import type { RangeSelection, TimeCursor } from "./cursor";
import type { ScopeData } from "./data";
import type { RouteOverlays } from "./routes";
import type { ViewKind } from "./layout";
import { ConsoleView } from "./views/console";
import { DevicesView } from "./views/devices";
import { FieldScopeView } from "./views/field";
import { GraphView } from "./views/graph";
import { StatisticsView } from "./views/statistics";
import { TableView } from "./views/table";
import { TimelineView } from "./views/timeline";

export interface ViewContext {
  readonly host: HostBridge;
  readonly cursor: TimeCursor;
  readonly selection: RangeSelection;
  readonly data: ScopeData;
  readonly routes: RouteOverlays;
}

export interface ViewSettings {
  readonly value: unknown;
  save(value: unknown): void;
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

type ViewFactory = new (context: ViewContext, settings: ViewSettings) => ScopeView;

const VIEWS: Readonly<Record<ViewKind, ViewFactory>> = {
  field: FieldScopeView,
  graph: GraphView,
  table: TableView,
  console: ConsoleView,
  devices: DevicesView,
  statistics: StatisticsView,
  timeline: TimelineView,
};

export function createView(
  kind: ViewKind,
  context: ViewContext,
  settings: ViewSettings,
): ScopeView {
  return new VIEWS[kind](context, settings);
}
