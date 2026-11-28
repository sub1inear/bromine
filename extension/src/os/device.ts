/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import * as vscode from "vscode";
import type { Cli } from "../shared/cli";

const LSUSB = ["lsusb"];
const LSUSB_KIND = "lsusb";
const POLL_INTERVAL = 3000;
const HAS_DEVICE = "bromine.hasDevice";

export type PortKind = "v5/system" | "v5/user";

export interface Port {
  readonly device: string;
  readonly desc: string;
  readonly controller: boolean;
}

interface PortReport {
  readonly device_type: string;
  readonly devices: readonly unknown[];
}

function isPortReport(value: unknown): value is PortReport {
  return (
    typeof value === "object" &&
    value !== null &&
    "device_type" in value &&
    "devices" in value &&
    Array.isArray(value.devices)
  );
}

function toPort(value: unknown): Port[] {
  if (typeof value !== "object" || value === null) {
    return [];
  }
  const device = "device" in value ? value.device : undefined;
  const desc = "desc" in value ? value.desc : undefined;
  const controller = "controller" in value ? value.controller : undefined;
  return typeof device === "string"
    ? [{ device, desc: typeof desc === "string" ? desc : "", controller: controller === true }]
    : [];
}

function samePorts(a: readonly Port[], b: readonly Port[]): boolean {
  return (
    a.length === b.length &&
    a.every((port, index) => {
      const other = b[index];
      return port.device === other?.device && port.desc === other.desc;
    })
  );
}

export class Devices implements vscode.Disposable {
  private system: readonly Port[] = [];
  private user: readonly Port[] = [];
  private timer: ReturnType<typeof setInterval> | undefined;
  private scanning: Promise<void> | undefined;
  private watchers = 0;
  private readonly changed = new vscode.EventEmitter<void>();
  readonly onDidChange = this.changed.event;

  constructor(
    private readonly cli: Cli,
    private readonly ready: () => Promise<void>,
  ) {}

  get systemPorts(): readonly Port[] {
    return this.system;
  }

  get userPorts(): readonly Port[] {
    return this.user;
  }

  watch(): vscode.Disposable {
    this.watchers += 1;
    if (this.watchers === 1) {
      void this.scan();
      this.timer = setInterval(() => {
        void this.scan();
      }, POLL_INTERVAL);
    }
    return new vscode.Disposable(() => {
      this.watchers -= 1;
      if (this.watchers === 0) {
        clearInterval(this.timer);
        this.timer = undefined;
      }
    });
  }

  scan(): Promise<void> {
    this.scanning ??= this.read().finally(() => {
      this.scanning = undefined;
    });
    return this.scanning;
  }

  async ports(kind: PortKind): Promise<readonly Port[]> {
    await this.scan();
    return kind === "v5/system" ? this.system : this.user;
  }

  async choose(kind: PortKind = "v5/system"): Promise<string[] | undefined> {
    const ports = await this.ports(kind);
    if (ports.length <= 1) {
      return [];
    }
    const picked = await vscode.window.showQuickPick(
      ports.map((port) => ({
        label: port.device,
        description: port.desc,
        iconPath: new vscode.ThemeIcon(port.controller ? "game" : "circuit-board"),
      })),
      { title: "Select a device", placeHolder: "Several devices are connected" },
    );
    return picked ? [picked.label] : undefined;
  }

  dispose(): void {
    clearInterval(this.timer);
    this.changed.dispose();
  }

  private async read(): Promise<void> {
    let system: Port[];
    let user: Port[];
    try {
      await this.ready();
      const outcome = await this.cli.run(LSUSB, { quiet: true });
      const data = outcome.results.get(LSUSB_KIND);
      const reports = Array.isArray(data) ? data.filter(isPortReport) : [];
      const find = (kind: PortKind): Port[] =>
        reports.find((report) => report.device_type === kind)?.devices.flatMap(toPort) ?? [];
      system = find("v5/system");
      user = find("v5/user");
    } catch {
      return;
    }
    if (samePorts(system, this.system) && samePorts(user, this.user)) {
      return;
    }
    this.system = system;
    this.user = user;
    await vscode.commands.executeCommand("setContext", HAS_DEVICE, system.length > 0);
    this.changed.fire();
  }
}
