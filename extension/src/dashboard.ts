/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import * as fs from "node:fs/promises";
import * as path from "node:path";
import * as vscode from "vscode";
import type { BrainInfo } from "./brain";
import { nodePort } from "./brain";
import type { Commands } from "./commands";
import type { CrashLog } from "./crashes";
import type { Devices } from "./device";
import type { Project, Projects } from "./project";
import { type BuildView, type DashboardState, KERNEL, type ProjectView } from "./protocol";
import { isMessage, post, runCommand, webviewHtml, webviewOptions } from "./webview";

const VIEW_PREFIX = "bromine.";
const PARTS = ["project", "device", "crashes"] as const;
type Part = (typeof PARTS)[number];
const HAS_CRASHES = "bromine.hasCrashes";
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

export class Dashboard implements vscode.Disposable {
  private readonly views = new Map<Part, vscode.WebviewView>();
  private readonly watching = new Map<Part, vscode.Disposable>();
  private timer: ReturnType<typeof setTimeout> | undefined;
  private readonly disposables: vscode.Disposable[] = [];

  constructor(
    private readonly extension: vscode.Uri,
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
    const crashContext = (): void => {
      void vscode.commands.executeCommand("setContext", HAS_CRASHES, crashes.list.length > 0);
    };
    crashContext();
    this.disposables.push(
      ...PARTS.map((part) =>
        vscode.window.registerWebviewViewProvider(`${VIEW_PREFIX}${part}`, {
          resolveWebviewView: (view) => {
            this.resolve(part, view);
          },
        }),
      ),
      watcher,
      crashes.onDidChange(crashContext),
      watcher.onDidCreate(update),
      watcher.onDidChange(update),
      watcher.onDidDelete(update),
      projects.onDidChange(update),
      devices.onDidChange(update),
      brain.onDidChange(update),
      crashes.onDidChange(update),
      commands.onDidChangeBusy(update),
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

  private resolve(part: Part, view: vscode.WebviewView): void {
    this.views.set(part, view);
    view.webview.options = webviewOptions(this.extension);
    view.webview.html = webviewHtml(view.webview, this.extension, "dashboard", part);
    const visibility = (): void => {
      this.watching.get(part)?.dispose();
      this.watching.delete(part);
      if (view.visible) {
        if (part === "device") {
          this.watching.set(part, this.devices.watch());
        }
        this.schedule();
      }
    };
    visibility();
    view.onDidChangeVisibility(visibility);
    view.onDidDispose(() => {
      this.watching.get(part)?.dispose();
      this.watching.delete(part);
      this.views.delete(part);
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
    for (const watching of this.watching.values()) {
      watching.dispose();
    }
    for (const disposable of this.disposables) {
      disposable.dispose();
    }
  }

  private schedule(): void {
    if (!this.visible()) {
      return;
    }
    clearTimeout(this.timer);
    this.timer = setTimeout(() => {
      void this.send();
    }, UPDATE_DELAY);
  }

  private async send(): Promise<void> {
    if (!this.visible()) {
      return;
    }
    const state = await this.state();
    for (const view of this.views.values()) {
      if (view.visible) {
        post(view.webview, { type: "dashboard", state });
      }
    }
  }

  private visible(part?: Part): boolean {
    const views = part ? [this.views.get(part)] : [...this.views.values()];
    return views.some((view) => view?.visible === true);
  }

  private async state(): Promise<DashboardState> {
    const projects = await Promise.all(this.projects.list.map((project) => this.project(project)));
    const active = this.projects.active?.root.fsPath;
    const busy = this.commands.current;
    return {
      projects,
      devices: this.brain.views(),
      crashes: this.crashes.list,
      ...(active ? { active } : {}),
      ...(busy ? { busy } : {}),
    };
  }

  private async project(project: Project): Promise<ProjectView> {
    const templates = project.templates;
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
}
