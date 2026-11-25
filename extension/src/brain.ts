/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import * as vscode from "vscode";
import type { Cli } from "./cli";
import type { Devices, Port } from "./device";

const VIEW_ID = "bromine.devices";
const STATUS_KIND = "status";
const PROGRAMS_KIND = "ls-programs";
const KIB = 1024;

export interface DeviceRef {
  readonly port: string;
}

export interface SlotRef extends DeviceRef {
  readonly slot: number;
}

interface Status {
  readonly system_version?: string | null;
  readonly cpu0_version?: string;
  readonly cpu1_version?: string;
  readonly system_id?: number | null;
  readonly team_number?: string | null;
  readonly robot_name?: string | null;
}

interface Program {
  readonly slot: number;
  readonly name: string;
  readonly description: string;
  readonly date: string;
  readonly size: number;
}

interface Details {
  readonly status: Status;
  readonly programs: readonly Program[];
}

type Node =
  | { readonly kind: "device"; readonly port: Port }
  | { readonly kind: "info"; readonly label: string; readonly value: string; readonly icon: string }
  | { readonly kind: "programs"; readonly port: string; readonly programs: readonly Program[] }
  | {
      readonly kind: "slot";
      readonly port: string;
      readonly slot: number;
      readonly program: Program;
    }
  | { readonly kind: "error"; readonly message: string };

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

export function isSlotRef(value: unknown): value is SlotRef {
  return isObject(value) && typeof value.port === "string" && typeof value.slot === "number";
}

function toProgram(value: unknown): Program[] {
  if (!isObject(value) || typeof value.slot !== "number") {
    return [];
  }
  const text = (key: string): string => (typeof value[key] === "string" ? value[key] : "");
  return [
    {
      slot: value.slot,
      name: text("name"),
      description: text("description"),
      date: text("date"),
      size: typeof value.size === "number" ? value.size : 0,
    },
  ];
}

function size(bytes: number): string {
  return bytes < KIB ? `${String(bytes)} B` : `${(bytes / KIB).toFixed(1)} KiB`;
}

class Tree implements vscode.TreeDataProvider<Node> {
  private readonly changed = new vscode.EventEmitter<Node | undefined>();
  readonly onDidChangeTreeData = this.changed.event;
  private readonly details = new Map<string, Promise<Details>>();

  constructor(
    private readonly cli: Cli,
    private readonly devices: Devices,
  ) {}

  refresh(port?: string): void {
    if (port) {
      this.details.delete(port);
    } else {
      this.details.clear();
    }
    this.changed.fire(undefined);
  }

  async getChildren(node?: Node): Promise<Node[]> {
    if (!node) {
      return this.devices.systemPorts.map((port) => ({ kind: "device", port }));
    }
    switch (node.kind) {
      case "device":
        return this.deviceChildren(node.port.device);
      case "programs":
        return node.programs.map((program) => ({
          kind: "slot",
          port: node.port,
          slot: program.slot,
          program,
        }));
      default:
        return [];
    }
  }

  getTreeItem(node: Node): vscode.TreeItem {
    switch (node.kind) {
      case "device": {
        const label = node.port.controller ? "V5 Controller" : "V5 Brain";
        const item = new vscode.TreeItem(label, vscode.TreeItemCollapsibleState.Expanded);
        item.id = `device:${node.port.device}`;
        item.description = node.port.device;
        item.tooltip = `${node.port.desc} (${node.port.device})`;
        item.iconPath = new vscode.ThemeIcon(node.port.controller ? "game" : "circuit-board");
        item.contextValue = "device";
        return item;
      }
      case "info": {
        const item = new vscode.TreeItem(node.label);
        item.description = node.value;
        item.iconPath = new vscode.ThemeIcon(node.icon);
        item.contextValue = "deviceInfo";
        return item;
      }
      case "programs": {
        const item = new vscode.TreeItem(
          "Programs",
          node.programs.length
            ? vscode.TreeItemCollapsibleState.Expanded
            : vscode.TreeItemCollapsibleState.None,
        );
        item.description = node.programs.length ? String(node.programs.length) : "none";
        item.iconPath = new vscode.ThemeIcon("files");
        return item;
      }
      case "slot": {
        const { program } = node;
        const item = new vscode.TreeItem(program.name || `slot_${String(node.slot)}.bin`);
        item.description = `Slot ${String(node.slot)}`;
        const tooltip = new vscode.MarkdownString();
        tooltip.appendMarkdown(
          `**${program.name || "Unnamed program"}** (slot ${String(node.slot)})`,
        );
        if (program.description) {
          tooltip.appendText(`\n\n${program.description}`);
        }
        tooltip.appendText(`\n\n${size(program.size)}${program.date ? `, ${program.date}` : ""}`);
        item.tooltip = tooltip;
        item.iconPath = new vscode.ThemeIcon("file-binary");
        item.contextValue = "program";
        return item;
      }
      case "error": {
        const item = new vscode.TreeItem(node.message);
        item.iconPath = new vscode.ThemeIcon("warning");
        return item;
      }
    }
  }

  private async deviceChildren(port: string): Promise<Node[]> {
    let details = this.details.get(port);
    if (!details) {
      details = this.load(port);
      this.details.set(port, details);
    }
    try {
      const { status, programs } = await details;
      const info = (label: string, value: string | null | undefined, icon: string): Node[] =>
        value ? [{ kind: "info", label, value, icon }] : [];
      return [
        ...info("VEXos", status.system_version, "versions"),
        ...info("Team number", status.team_number, "symbol-number"),
        ...info("Robot name", status.robot_name, "tag"),
        { kind: "programs", port, programs },
      ];
    } catch (error) {
      this.details.delete(port);
      return [{ kind: "error", message: error instanceof Error ? error.message : String(error) }];
    }
  }

  private async load(port: string): Promise<Details> {
    const status = await this.cli.runChecked(["v5", "status", port], { quiet: true });
    const programs = await this.cli.runChecked(["v5", "ls-programs", port], { quiet: true });
    const data = status.results.get(STATUS_KIND);
    const list = programs.results.get(PROGRAMS_KIND);
    return {
      status: isObject(data) ? data : {},
      programs: Array.isArray(list) ? list.flatMap(toProgram) : [],
    };
  }
}

export class BrainView implements vscode.Disposable {
  private readonly tree: Tree;
  private readonly view: vscode.TreeView<Node>;
  private readonly disposables: vscode.Disposable[] = [];
  private watching: vscode.Disposable | undefined;

  constructor(cli: Cli, devices: Devices) {
    this.tree = new Tree(cli, devices);
    this.view = vscode.window.createTreeView(VIEW_ID, {
      treeDataProvider: this.tree,
      showCollapseAll: true,
    });
    const update = (): void => {
      this.watching?.dispose();
      this.watching = this.view.visible ? devices.watch() : undefined;
    };
    update();
    this.disposables.push(
      this.view,
      this.view.onDidChangeVisibility(update),
      devices.onDidChange(() => {
        this.tree.refresh();
      }),
      vscode.commands.registerCommand("bromine.refreshDevices", async (node?: unknown) => {
        const port = nodePort(node);
        if (port) {
          this.tree.refresh(port);
          return;
        }
        await devices.scan();
        this.tree.refresh();
      }),
    );
  }

  refresh(port?: string): void {
    this.tree.refresh(port);
  }

  dispose(): void {
    this.watching?.dispose();
    for (const disposable of this.disposables) {
      disposable.dispose();
    }
  }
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
