/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import * as fs from "node:fs/promises";
import * as path from "node:path";
import * as vscode from "vscode";
import type { Bootstrap } from "./bootstrap";
import type { BrainInfo } from "./brain";
import { nodePort } from "./brain";
import type { Cli } from "./cli";
import type { Commands } from "./commands";
import type { CrashLog } from "./crashes";
import type { Devices } from "./device";
import type { Project, Projects } from "./project";
import {
  type BuildView,
  type DashboardState,
  isBromine,
  KERNEL,
  type ProjectView,
} from "./protocol";
import { parseUpgrades, PROJECT_REPORT } from "./templates";
import { isMessage, post, runCommand, webviewHtml, webviewOptions } from "./webview";

const VIEW_ID = "bromine.dashboard";
const BIN_DIRECTORY = "bin";
const HOT_BIN = "hot.package.bin";
const COLD_BIN = "cold.package.bin";
const MONOLITH_BIN = "monolith.bin";
const BIN_PATTERN = `**/${BIN_DIRECTORY}/{${HOT_BIN},${COLD_BIN},${MONOLITH_BIN}}`;
const UPDATE_DELAY = 50;

async function stat(file: string): Promise<{ size: number; time: number } | undefined> {
  try {
    const info = await fs.stat(file);
    return { size: info.size, time: info.mtimeMs };
  } catch {
    return undefined;
  }
}

async function buildView(project: Project): Promise<BuildView | undefined> {
  const bin = path.join(project.root.fsPath, BIN_DIRECTORY);
  const [hot, cold, monolith] = await Promise.all(
    [HOT_BIN, COLD_BIN, MONOLITH_BIN].map((name) => stat(path.join(bin, name))),
  );
  const times = [hot, cold, monolith].flatMap((file) => (file ? [file.time] : []));
  if (times.length === 0) {
    return undefined;
  }
  return {
    built: Math.max(...times),
    ...(hot ? { hot: hot.size } : {}),
    ...(cold ? { cold: cold.size } : {}),
    ...(monolith ? { monolith: monolith.size } : {}),
  };
}

function signature(project: Project): string {
  const templates = project.templates.map((t) => `${t.name}@${t.version}:${t.origin}`);
  return [project.root.fsPath, ...templates].join("|");
}

export class Dashboard implements vscode.WebviewViewProvider, vscode.Disposable {
  private view: vscode.WebviewView | undefined;
  private watching: vscode.Disposable | undefined;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private readonly upgrades = new Map<string, ReadonlyMap<string, string>>();
  private readonly checked = new Map<string, string>();
  private checking = 0;
  private readonly disposables: vscode.Disposable[] = [];

  constructor(
    private readonly extension: vscode.Uri,
    private readonly cli: Cli,
    private readonly bootstrap: Bootstrap,
    private readonly projects: Projects,
    private readonly devices: Devices,
    private readonly brain: BrainInfo,
    private readonly crashes: CrashLog,
    private readonly commands: Commands,
  ) {
    const watcher = vscode.workspace.createFileSystemWatcher(BIN_PATTERN);
    const update = (): void => {
      this.schedule();
    };
    this.disposables.push(
      vscode.window.registerWebviewViewProvider(VIEW_ID, this),
      watcher,
      watcher.onDidCreate(update),
      watcher.onDidChange(update),
      watcher.onDidDelete(update),
      projects.onDidChange(() => {
        this.checkUpgrades(false);
        this.schedule();
      }),
      devices.onDidChange(update),
      brain.onDidChange(update),
      crashes.onDidChange(update),
      commands.onDidChangeBusy(update),
      vscode.commands.registerCommand("bromine.checkUpgrades", () => {
        this.checkUpgrades(true);
      }),
      vscode.commands.registerCommand("bromine.clearCrashes", () => crashes.clear()),
      vscode.commands.registerCommand("bromine.refreshDevices", async (node?: unknown) => {
        const port = nodePort(node);
        if (port) {
          brain.refresh(port);
          return;
        }
        await devices.scan();
        brain.refresh();
      }),
    );
  }

  resolveWebviewView(view: vscode.WebviewView): void {
    this.view = view;
    view.webview.options = webviewOptions(this.extension);
    view.webview.html = webviewHtml(view.webview, this.extension, "dashboard");
    const visibility = (): void => {
      this.watching?.dispose();
      this.watching = view.visible ? this.devices.watch() : undefined;
      if (view.visible) {
        this.checkUpgrades(false);
        this.schedule();
      }
    };
    visibility();
    view.onDidChangeVisibility(visibility);
    view.onDidDispose(() => {
      this.watching?.dispose();
      this.watching = undefined;
      this.view = undefined;
    });
    view.webview.onDidReceiveMessage((message: unknown) => {
      if (!isMessage(message)) {
        return;
      }
      if (message.type === "ready") {
        this.schedule();
      } else {
        runCommand(message);
      }
    });
  }

  dispose(): void {
    clearTimeout(this.timer);
    this.watching?.dispose();
    for (const disposable of this.disposables) {
      disposable.dispose();
    }
  }

  private schedule(): void {
    if (!this.view?.visible) {
      return;
    }
    clearTimeout(this.timer);
    this.timer = setTimeout(() => {
      void this.send();
    }, UPDATE_DELAY);
  }

  private async send(): Promise<void> {
    const view = this.view;
    if (!view) {
      return;
    }
    post(view.webview, { type: "dashboard", state: await this.state() });
  }

  private async state(): Promise<DashboardState> {
    const projects = await Promise.all(this.projects.list.map((project) => this.project(project)));
    const active = this.projects.active?.root.fsPath;
    const busy = this.commands.current;
    return {
      checking: this.checking > 0,
      projects,
      devices: this.brain.views(),
      crashes: this.crashes.list,
      ...(active ? { active } : {}),
      ...(busy ? { busy } : {}),
    };
  }

  private async project(project: Project): Promise<ProjectView> {
    const upgrades = this.upgrades.get(project.root.fsPath);
    const templates = project.templates.map((template) => {
      const upgrade = upgrades?.get(template.name);
      const switching = template.name === KERNEL && !isBromine(template);
      return upgrade && !switching ? { ...template, upgrade } : template;
    });
    const kernel = templates.find((template) => template.name === KERNEL);
    const build = await buildView(project);
    return {
      root: project.root.fsPath,
      name: project.name,
      folder: vscode.workspace.asRelativePath(project.root),
      target: project.target,
      slot: project.slot,
      after: project.after,
      templates,
      ...(kernel ? { kernel } : {}),
      ...(build ? { build } : {}),
    };
  }

  private checkUpgrades(force: boolean): void {
    const project = this.projects.active;
    if (!project || !this.view?.visible) {
      return;
    }
    const key = signature(project);
    if (!force && this.checked.get(project.root.fsPath) === key) {
      return;
    }
    this.checked.set(project.root.fsPath, key);
    this.checking += 1;
    this.schedule();
    void (async () => {
      try {
        await this.bootstrap.ready();
        const root = project.root.fsPath;
        const args = ["conductor", "info-project", "--ls-upgrades", "--project", root];
        const outcome = await this.cli.run(args, { quiet: true });
        const found = parseUpgrades(outcome.results.get(PROJECT_REPORT));
        this.upgrades.set(root, new Map(found.map((upgrade) => [upgrade.name, upgrade.version])));
      } catch {
        this.checked.delete(project.root.fsPath);
      } finally {
        this.checking -= 1;
        this.schedule();
      }
    })();
  }
}
