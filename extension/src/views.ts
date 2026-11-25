/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import * as vscode from "vscode";
import type { Devices } from "./device";
import type { Projects } from "./project";

const VIEW_ID = "bromine.view";
const STATUS_PRIORITY = 100;
const KERNEL = "kernel";

type Node =
  | { readonly kind: "project" }
  | { readonly kind: "template"; readonly name: string; readonly version: string };

class Tree implements vscode.TreeDataProvider<Node> {
  private readonly changed = new vscode.EventEmitter<undefined>();
  readonly onDidChangeTreeData = this.changed.event;

  constructor(private readonly projects: Projects) {}

  refresh(): void {
    this.changed.fire(undefined);
  }

  getChildren(node?: Node): Node[] {
    if (!node) {
      return this.projects.active ? [{ kind: "project" }] : [];
    }
    if (node.kind !== "project") {
      return [];
    }
    return [...(this.projects.active?.templates ?? [])]
      .sort((a, b) => Number(b.name === KERNEL) - Number(a.name === KERNEL))
      .map((template) => ({ kind: "template", ...template }));
  }

  getTreeItem(node: Node): vscode.TreeItem {
    if (node.kind === "project") {
      const project = this.projects.active;
      const item = new vscode.TreeItem(
        project?.name ?? "",
        vscode.TreeItemCollapsibleState.Expanded,
      );
      item.description = project ? `${project.target}, slot ${String(project.slot)}` : "";
      item.tooltip = project?.root.fsPath ?? "";
      item.iconPath = new vscode.ThemeIcon("project");
      item.contextValue = "project";
      if (project) {
        item.resourceUri = project.root;
      }
      return item;
    }
    const item = new vscode.TreeItem(node.name);
    item.description = node.version;
    item.iconPath = new vscode.ThemeIcon(node.name === KERNEL ? "chip" : "package");
    item.contextValue = "projectTemplate";
    return item;
  }
}

export function createViews(projects: Projects, devices: Devices): vscode.Disposable[] {
  const tree = new Tree(projects);
  const project = vscode.window.createStatusBarItem(
    "bromine.project",
    vscode.StatusBarAlignment.Left,
    STATUS_PRIORITY,
  );
  project.name = "Bromine Project";
  project.command = "bromine.selectProject";
  const device = vscode.window.createStatusBarItem(
    "bromine.device",
    vscode.StatusBarAlignment.Left,
    STATUS_PRIORITY - 1,
  );
  device.name = "Bromine V5";
  device.command = "bromine.devices.focus";
  const upload = vscode.window.createStatusBarItem(
    "bromine.buildUpload",
    vscode.StatusBarAlignment.Left,
    STATUS_PRIORITY - 2,
  );
  upload.name = "Bromine Build & Upload";
  upload.text = "$(cloud-upload)";
  upload.tooltip = "Build & Upload";
  upload.command = "bromine.buildUpload";
  let watching: vscode.Disposable | undefined;

  const updateDevice = (): void => {
    const ports = devices.systemPorts;
    if (!projects.active) {
      device.hide();
      return;
    }
    const [first] = ports;
    if (!first) {
      device.text = "$(debug-disconnect) No V5";
      device.tooltip = "No V5 brain or controller is connected";
    } else {
      const kind = first.controller ? "Controller" : "Brain";
      device.text = `$(${first.controller ? "game" : "circuit-board"}) ${ports.length > 1 ? `${String(ports.length)} V5s` : `V5 ${kind}`}`;
      device.tooltip = ports.map((port) => `${port.desc} (${port.device})`).join("\n");
    }
    device.show();
  };

  const update = (): void => {
    tree.refresh();
    const active = projects.active;
    if (!active) {
      watching?.dispose();
      watching = undefined;
      project.hide();
      upload.hide();
      updateDevice();
      return;
    }
    watching ??= devices.watch();
    project.text = `$(project) ${active.name}`;
    project.tooltip =
      projects.list.length > 1
        ? `${active.root.fsPath}\nSelect another project`
        : active.root.fsPath;
    project.show();
    upload.show();
    updateDevice();
  };
  update();

  return [
    vscode.window.createTreeView(VIEW_ID, { treeDataProvider: tree }),
    projects.onDidChange(update),
    devices.onDidChange(updateDevice),
    vscode.Disposable.from(project, device, upload),
    new vscode.Disposable(() => {
      watching?.dispose();
    }),
  ];
}
