/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import * as vscode from "vscode";
import type { Cli } from "../shared/cli";
import type { Devices, Port } from "./device";
import type { DeviceView, ProgramView } from "./protocol";

const STATUS_KIND = "status";
const PROGRAMS_KIND = "ls-programs";

export interface DeviceRef {
  readonly port: string;
}

export interface SlotRef extends DeviceRef {
  readonly slot: number;
}

interface Details {
  readonly vexos?: string;
  readonly team?: string;
  readonly robot?: string;
  readonly programs: readonly ProgramView[];
}

type Entry =
  | { readonly state: "loading" }
  | { readonly state: "loaded"; readonly details: Details }
  | { readonly state: "failed"; readonly error: string };

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

export function isSlotRef(value: unknown): value is SlotRef {
  return isObject(value) && typeof value.port === "string" && typeof value.slot === "number";
}

export function nodePort(node: unknown): string | undefined {
  if (!isObject(node)) {
    return undefined;
  }
  if (isObject(node.port) && typeof node.port.device === "string") {
    return node.port.device;
  }
  return typeof node.port === "string" ? node.port : undefined;
}

function optional(value: unknown): string | undefined {
  return typeof value === "string" && value ? value : undefined;
}

function toProgram(value: unknown): ProgramView[] {
  if (!isObject(value) || typeof value.slot !== "number") {
    return [];
  }
  return [
    {
      slot: value.slot,
      name: optional(value.name) ?? "",
      date: optional(value.date) ?? "",
      size: typeof value.size === "number" ? value.size : 0,
    },
  ];
}

export class BrainInfo implements vscode.Disposable {
  private readonly entries = new Map<string, Entry>();
  private readonly changed = new vscode.EventEmitter<void>();
  readonly onDidChange = this.changed.event;

  constructor(
    private readonly cli: Cli,
    private readonly devices: Devices,
  ) {}

  views(): DeviceView[] {
    const ports = this.devices.systemPorts;
    for (const port of this.entries.keys()) {
      if (!ports.some((found) => found.device === port)) {
        this.entries.delete(port);
      }
    }
    return ports.map((port) => this.view(port));
  }

  refresh(port?: string): void {
    if (port) {
      this.entries.delete(port);
    } else {
      this.entries.clear();
    }
    this.changed.fire();
  }

  dispose(): void {
    this.changed.dispose();
  }

  private view(port: Port): DeviceView {
    let entry = this.entries.get(port.device);
    if (!entry) {
      entry = { state: "loading" };
      this.entries.set(port.device, entry);
      void this.load(port.device);
    }
    const base = { port: port.device, controller: port.controller };
    switch (entry.state) {
      case "loading":
        return { ...base, loading: true, programs: [] };
      case "failed":
        return { ...base, loading: false, error: entry.error, programs: [] };
      case "loaded":
        return { ...base, loading: false, ...entry.details };
    }
  }

  private async load(port: string): Promise<void> {
    let entry: Entry;
    try {
      const status = await this.cli.runChecked(["v5", "status", port], { quiet: true });
      const programs = await this.cli.runChecked(["v5", "ls-programs", port], { quiet: true });
      const data = status.results.get(STATUS_KIND);
      const list = programs.results.get(PROGRAMS_KIND);
      const fields = isObject(data) ? data : {};
      const vexos = optional(fields.system_version);
      const team = optional(fields.team_number);
      const robot = optional(fields.robot_name);
      entry = {
        state: "loaded",
        details: {
          ...(vexos ? { vexos } : {}),
          ...(team ? { team } : {}),
          ...(robot ? { robot } : {}),
          programs: Array.isArray(list) ? list.flatMap(toProgram) : [],
        },
      };
    } catch (error) {
      entry = { state: "failed", error: error instanceof Error ? error.message : String(error) };
    }
    if (this.entries.get(port)?.state === "loading") {
      this.entries.set(port, entry);
      this.changed.fire();
    }
  }
}
