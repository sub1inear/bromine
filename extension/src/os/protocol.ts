/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

export const BROMINE_ORIGIN = "bromine-mainline";
const BROMINE_BUILD = /\+bromine(?:\.|$)/;
export const PROS_ORIGIN = "pros-mainline";
export const LOCAL_ORIGIN = "local";
export const KERNEL = "kernel";
export const LIBLVGL = "liblvgl";
export const HOT_LIMIT = 0x00800000;
export const TEAM_NUMBER_LIMIT = 7;
export const ROBOT_NAME_LIMIT = 16;
export const SLOTS = [1, 2, 3, 4, 5, 6, 7, 8];
export const ICONS = [
  "pros",
  "pizza",
  "planet",
  "alien",
  "ufo",
  "robot",
  "clawbot",
  "question",
  "X",
  "power",
];
export const AFTER_UPLOAD = ["screen", "run", "none"] as const;
export type AfterUpload = (typeof AFTER_UPLOAD)[number];
export const DEFAULT_ICON = "pros";
export const DEFAULT_AFTER: AfterUpload = "screen";
export const DEFAULT_DESCRIPTION = "Made with PROS";

export interface TemplateView {
  readonly name: string;
  readonly version: string;
  readonly origin: string;
  readonly upgrade?: string;
}

export interface BuildView {
  readonly hot?: number;
  readonly cold?: number;
  readonly monolith?: number;
  readonly built: number;
}

export interface ProjectView {
  readonly root: string;
  readonly name: string;
  readonly folder: string;
  readonly target: string;
  readonly slot: number;
  readonly after: AfterUpload;
  readonly kernel?: TemplateView;
  readonly templates: readonly TemplateView[];
  readonly build?: BuildView;
}

export interface ProgramView {
  readonly slot: number;
  readonly name: string;
  readonly size: number;
  readonly date: string;
}

export interface DeviceView {
  readonly port: string;
  readonly controller: boolean;
  readonly loading: boolean;
  readonly error?: string;
  readonly vexos?: string;
  readonly team?: string;
  readonly robot?: string;
  readonly programs: readonly ProgramView[];
}

export interface CrashView {
  readonly id: string;
  readonly time: number;
  readonly title: string;
  readonly task?: string;
  readonly project?: string;
  readonly addresses: readonly string[];
}

export interface DashboardState {
  readonly busy?: string;
  readonly active?: string;
  readonly projects: readonly ProjectView[];
  readonly devices: readonly DeviceView[];
  readonly crashes: readonly CrashView[];
}

export interface CatalogVersion {
  readonly version: string;
  readonly origin: string;
  readonly cached: boolean;
}

export interface CatalogEntry {
  readonly name: string;
  readonly description?: string;
  readonly homepage?: string;
  readonly logo?: string;
  readonly versions: readonly CatalogVersion[];
  readonly installed?: TemplateView;
}

export interface CatalogState {
  readonly loading: boolean;
  readonly error?: string;
  readonly target: string;
  readonly project?: string;
  readonly entries: readonly CatalogEntry[];
}

export type ProjectField = "name" | "description" | "slot" | "icon" | "after";

export interface ProjectSettings {
  readonly error?: string;
  readonly name: string;
  readonly description: string;
  readonly slot: number;
  readonly icon: string;
  readonly after: AfterUpload;
  readonly target: string;
  readonly templates: readonly TemplateView[];
}

export type ToWebview =
  | { readonly type: "dashboard"; readonly state: DashboardState }
  | { readonly type: "catalog"; readonly state: CatalogState }
  | { readonly type: "settings"; readonly settings: ProjectSettings };

export type FromWebview =
  | { readonly type: "ready" }
  | { readonly type: "command"; readonly command: string; readonly arg?: unknown }
  | { readonly type: "open"; readonly url: string }
  | { readonly type: "set"; readonly field: ProjectField; readonly value: string | number };

export function originLabel(origin: string): string {
  switch (origin) {
    case BROMINE_ORIGIN:
      return "Bromine OS";
    case PROS_ORIGIN:
      return "PROS";
    default:
      return origin;
  }
}

export interface Versioned {
  readonly version: string;
  readonly origin: string;
}

export function isBromine(template: Versioned | undefined): boolean {
  return (
    template !== undefined &&
    (template.origin === BROMINE_ORIGIN || BROMINE_BUILD.test(template.version))
  );
}
