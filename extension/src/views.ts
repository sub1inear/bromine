/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import * as vscode from "vscode";
import type { Projects } from "./project";

const VIEW_ID = "bromine.view";
const STATUS_PRIORITY = 100;

interface Action {
  readonly label: string;
  readonly command: string;
  readonly icon: string;
}

interface Group {
  readonly label: string;
  readonly actions: readonly Action[];
}

const GROUPS: readonly Group[] = [
  {
    label: "Quick Actions",
    actions: [
      { label: "Build & Upload", command: "bromine.buildUpload", icon: "cloud-upload" },
      { label: "Upload", command: "bromine.upload", icon: "arrow-up" },
      { label: "Build", command: "bromine.build", icon: "tools" },
      { label: "Clean", command: "bromine.clean", icon: "trash" },
      { label: "Run", command: "bromine.run", icon: "play" },
      { label: "Stop", command: "bromine.stop", icon: "debug-stop" },
    ],
  },
  {
    label: "V5 Brain",
    actions: [
      { label: "Brain Terminal", command: "bromine.terminal", icon: "terminal" },
      { label: "Capture Screen", command: "bromine.capture", icon: "device-camera" },
      { label: "Set Team Number", command: "bromine.setTeamNumber", icon: "symbol-number" },
      { label: "Set Robot Name", command: "bromine.setRobotName", icon: "tag" },
    ],
  },
  {
    label: "Conductor",
    actions: [
      { label: "New Project", command: "bromine.newProject", icon: "new-folder" },
      { label: "Install Template", command: "bromine.installTemplate", icon: "add" },
      { label: "Upgrade Project", command: "bromine.upgradeProject", icon: "arrow-circle-up" },
      { label: "Project Information", command: "bromine.infoProject", icon: "info" },
      { label: "Reset Conductor", command: "bromine.resetConductor", icon: "discard" },
    ],
  },
];

type Node =
  | { readonly kind: "project" }
  | { readonly kind: "template"; readonly name: string; readonly version: string }
  | { readonly kind: "group"; readonly group: Group }
  | { readonly kind: "action"; readonly action: Action };

class Tree implements vscode.TreeDataProvider<Node> {
  private readonly changed = new vscode.EventEmitter<undefined>();
  readonly onDidChangeTreeData = this.changed.event;

  constructor(private readonly projects: Projects) {}

  refresh(): void {
    this.changed.fire(undefined);
  }

  getChildren(node?: Node): Node[] {
    if (!node) {
      if (!this.projects.active) {
        return [];
      }
      return [{ kind: "project" }, ...GROUPS.map((group): Node => ({ kind: "group", group }))];
    }
    switch (node.kind) {
      case "project":
        return (this.projects.active?.templates ?? []).map((template) => ({
          kind: "template",
          ...template,
        }));
      case "group":
        return node.group.actions.map((action) => ({ kind: "action", action }));
      default:
        return [];
    }
  }

  getTreeItem(node: Node): vscode.TreeItem {
    const expanded = vscode.TreeItemCollapsibleState.Expanded;
    switch (node.kind) {
      case "project": {
        const project = this.projects.active;
        const item = new vscode.TreeItem(project?.name ?? "", expanded);
        item.description = project?.target ?? "";
        item.tooltip = project?.root.fsPath ?? "";
        item.iconPath = new vscode.ThemeIcon("project");
        item.contextValue = "project";
        return item;
      }
      case "template": {
        const item = new vscode.TreeItem(node.name);
        item.description = node.version;
        item.iconPath = new vscode.ThemeIcon("package");
        item.contextValue = "projectTemplate";
        return item;
      }
      case "group":
        return new vscode.TreeItem(node.group.label, expanded);
      case "action": {
        const item = new vscode.TreeItem(node.action.label);
        item.iconPath = new vscode.ThemeIcon(node.action.icon);
        item.command = { title: node.action.label, command: node.action.command };
        return item;
      }
    }
  }
}

export function createViews(projects: Projects): vscode.Disposable[] {
  const tree = new Tree(projects);
  const project = vscode.window.createStatusBarItem(
    vscode.StatusBarAlignment.Left,
    STATUS_PRIORITY,
  );
  project.command = "bromine.selectProject";
  const upload = vscode.window.createStatusBarItem(
    vscode.StatusBarAlignment.Left,
    STATUS_PRIORITY - 1,
  );
  upload.text = "$(cloud-upload)";
  upload.tooltip = "Build & Upload";
  upload.command = "bromine.buildUpload";

  const update = (): void => {
    tree.refresh();
    const active = projects.active;
    if (!active) {
      project.hide();
      upload.hide();
      return;
    }
    project.text = `$(project) ${active.name}`;
    project.tooltip = `Bromine project: ${active.root.fsPath}`;
    project.show();
    upload.show();
  };
  update();

  return [
    vscode.window.registerTreeDataProvider(VIEW_ID, tree),
    projects.onDidChange(update),
    vscode.Disposable.from(project, upload),
  ];
}
