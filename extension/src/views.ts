/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import * as vscode from "vscode";
import { usesProsKernel } from "./commands";
import type { Devices } from "./device";
import type { Projects } from "./project";

const STATUS_PRIORITY = 100;
const USES_PROS_KERNEL = "bromine.usesProsKernel";

export function createViews(projects: Projects, devices: Devices): vscode.Disposable[] {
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
  device.name = "Bromine Brain";
  device.command = "bromine.device.focus";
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
      device.text = "$(debug-disconnect) No brain";
      device.tooltip = "Nothing connected";
    } else {
      const kind = first.controller ? "Controller" : "Brain";
      device.text = `$(${first.controller ? "game" : "circuit-board"}) ${ports.length > 1 ? `${String(ports.length)} devices` : kind}`;
      device.tooltip = ports.map((port) => `${port.desc} (${port.device})`).join("\n");
    }
    device.show();
  };

  const update = (): void => {
    const active = projects.active;
    if (!active) {
      watching?.dispose();
      watching = undefined;
      project.hide();
      upload.hide();
      void vscode.commands.executeCommand("setContext", USES_PROS_KERNEL, false);
      updateDevice();
      return;
    }
    watching ??= devices.watch();
    project.text = `$(project) ${active.name}`;
    project.tooltip =
      projects.list.length > 1
        ? `${active.root.fsPath}\nClick to switch projects`
        : active.root.fsPath;
    project.show();
    upload.show();
    void vscode.commands.executeCommand("setContext", USES_PROS_KERNEL, usesProsKernel(active));
    updateDevice();
  };
  update();

  return [
    projects.onDidChange(update),
    devices.onDidChange(updateDevice),
    vscode.Disposable.from(project, device, upload),
    new vscode.Disposable(() => {
      watching?.dispose();
    }),
  ];
}
