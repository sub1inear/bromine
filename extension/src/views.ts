/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import * as vscode from "vscode";
import { type Commands, usesProsKernel } from "./commands";
import type { Devices } from "./device";
import type { Project, Projects } from "./project";
import { KERNEL } from "./protocol";

const STATUS_PRIORITY = 100;
const PROMPTED_KEY = "bromine.kernelPrompted";
const NEVER_KEY = "bromine.kernelNeverPrompt";
const USES_PROS_KERNEL = "bromine.usesProsKernel";
const WARNING_BACKGROUND = "statusBarItem.warningBackground";

export interface ViewState {
  readonly workspace: vscode.Memento;
  readonly global: vscode.Memento;
}

async function promptSwitch(project: Project, commands: Commands, state: ViewState): Promise<void> {
  const prompted = state.workspace.get<string[]>(PROMPTED_KEY, []);
  if (state.global.get<boolean>(NEVER_KEY, false) || prompted.includes(project.root.fsPath)) {
    return;
  }
  await state.workspace.update(PROMPTED_KEY, [...prompted, project.root.fsPath]);
  const kernel = project.templates.find((template) => template.name === KERNEL);
  const change = "Switch Now";
  const later = "Later";
  const never = "Don't Ask Again";
  const choice = await vscode.window.showInformationMessage(
    `${project.name} still runs the PROS kernel${kernel ? ` ${kernel.version}` : ""}. Switch it to the Bromine kernel?`,
    change,
    later,
    never,
  );
  if (choice === change) {
    await commands.switchProject(project);
  } else if (choice === never) {
    await state.global.update(NEVER_KEY, true);
  }
}

export function createViews(
  projects: Projects,
  devices: Devices,
  commands: Commands,
  state: ViewState,
): vscode.Disposable[] {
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
  device.command = "bromine.dashboard.focus";
  const upload = vscode.window.createStatusBarItem(
    "bromine.buildUpload",
    vscode.StatusBarAlignment.Left,
    STATUS_PRIORITY - 2,
  );
  upload.name = "Bromine Build & Upload";
  upload.text = "$(cloud-upload)";
  upload.tooltip = "Build & Upload";
  upload.command = "bromine.buildUpload";
  const kernel = vscode.window.createStatusBarItem(
    "bromine.switchKernel",
    vscode.StatusBarAlignment.Left,
    STATUS_PRIORITY - 3,
  );
  kernel.name = "Bromine Kernel";
  kernel.text = "$(arrow-swap) Use Bromine Kernel";
  kernel.command = "bromine.switchKernel";
  kernel.backgroundColor = new vscode.ThemeColor(WARNING_BACKGROUND);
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
      device.tooltip = "No V5 brain or controller connected";
    } else {
      const kind = first.controller ? "Controller" : "Brain";
      device.text = `$(${first.controller ? "game" : "circuit-board"}) ${ports.length > 1 ? `${String(ports.length)} V5s` : `V5 ${kind}`}`;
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
      kernel.hide();
      void vscode.commands.executeCommand("setContext", USES_PROS_KERNEL, false);
      updateDevice();
      return;
    }
    watching ??= devices.watch();
    project.text = `$(project) ${active.name}`;
    project.tooltip =
      projects.list.length > 1
        ? `${active.root.fsPath}\nClick to choose another project`
        : active.root.fsPath;
    project.show();
    upload.show();
    const pros = usesProsKernel(active);
    void vscode.commands.executeCommand("setContext", USES_PROS_KERNEL, pros);
    if (pros) {
      kernel.tooltip = `${active.name} runs the PROS kernel. Click to switch to the Bromine kernel.`;
      kernel.show();
      void promptSwitch(active, commands, state);
    } else {
      kernel.hide();
    }
    updateDevice();
  };
  update();

  return [
    projects.onDidChange(update),
    devices.onDidChange(updateDevice),
    vscode.Disposable.from(project, device, upload, kernel),
    new vscode.Disposable(() => {
      watching?.dispose();
    }),
  ];
}
