import type { Point, Pose } from "../shared/field/description";
import type { Route, RouteEntry } from "../path/protocol";

export const TOPIC_KINDS = ["number", "boolean", "text", "pose", "poses", "segments"] as const;

export type TopicKind = (typeof TOPIC_KINDS)[number];

export interface Topic {
  readonly name: string;
  readonly kind: TopicKind;
  readonly unit: string | null;
}

export interface Segment {
  readonly start: Point;
  readonly end: Point;
}

export type TopicValue = number | boolean | string | Pose | readonly Pose[] | readonly Segment[];

export interface Series {
  readonly topic: string;
  readonly times: readonly number[];
  readonly values: readonly TopicValue[];
}

export const LOG_LEVELS = ["debug", "info", "warn", "error"] as const;

export type LogLevel = (typeof LOG_LEVELS)[number];

export interface SourceLocation {
  readonly file: string;
  readonly line: number;
}

export interface LogRecord {
  readonly time: number;
  readonly level: LogLevel;
  readonly tag: string;
  readonly text: string;
  readonly truncated: boolean;
  readonly source: SourceLocation | null;
}

export interface Device {
  readonly port: number;
  readonly name: string;
  readonly kind: string;
  readonly connected: boolean;
  readonly temperature: number | null;
  readonly current: number | null;
  readonly velocity: number | null;
  readonly faults: readonly string[];
}

export interface DeviceSnapshot {
  readonly time: number;
  readonly devices: readonly Device[];
}

export const EVENT_LANES = ["competition", "motion", "fault"] as const;

export type EventLane = (typeof EVENT_LANES)[number];

export interface TimelineEvent {
  readonly id: string;
  readonly lane: EventLane;
  readonly label: string;
  readonly start: number;
  readonly end: number | null;
  readonly asynchronous: boolean;
}

export type SourceKind = "usb" | "radio" | "sim" | "log";

export interface Source {
  readonly kind: SourceKind;
  readonly name: string;
}

export type ToScope =
  | { readonly type: "session"; readonly source: Source | null; readonly live: boolean }
  | { readonly type: "topics"; readonly topics: readonly Topic[] }
  | { readonly type: "samples"; readonly series: readonly Series[] }
  | { readonly type: "records"; readonly records: readonly LogRecord[] }
  | ({ readonly type: "devices" } & DeviceSnapshot)
  | { readonly type: "events"; readonly events: readonly TimelineEvent[] };

export interface RouteKey {
  readonly file: string;
  readonly name: string;
}

export type ToScopeHost =
  | { readonly type: "routes"; readonly routes: readonly RouteEntry[] }
  | ({
      readonly type: "overlay";
      readonly route: Route | null;
      readonly error: string | null;
    } & RouteKey)
  | { readonly type: "error"; readonly message: string };

export type StopReason = "button" | "escape" | "space" | "blur" | "hidden" | "close";

export type FromScope =
  | { readonly type: "stop"; readonly reason: StopReason }
  | { readonly type: "watchRoutes"; readonly routes: readonly RouteKey[] };
