/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import * as path from "node:path";
import * as vscode from "vscode";
import type { Activity } from "../shared/activity";
import { AFTER_UPLOAD, type AfterUpload, DEFAULT_AFTER } from "./protocol";

export const PROJECT_FILE = "project.pros";
const PICKLE_STATE = "py/state";
const DEFAULT_TARGET = "v5";
const DEFAULT_SLOT = 1;
const EXCLUDE = "**/{node_modules,bin,.d,.bromine-sim}/**";
const SEARCH_LIMIT = 64;
const ACTIVE_KEY = "bromine.activeProject";
const HAS_PROJECT = "bromine.hasProject";
const HAS_MANY_PROJECTS = "bromine.hasManyProjects";

export interface Template {
  readonly name: string;
  readonly version: string;
  readonly origin: string;
}

export interface Project {
  readonly root: vscode.Uri;
  readonly name: string;
  readonly target: string;
  readonly slot: number;
  readonly after: AfterUpload;
  readonly templates: readonly Template[];
}

type Fields = Record<string, unknown>;

function isObject(value: unknown): value is Fields {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function unpickle(value: unknown): Fields | undefined {
  if (!isObject(value)) {
    return undefined;
  }
  return isObject(value[PICKLE_STATE]) ? value[PICKLE_STATE] : value;
}

function text(value: unknown): string {
  return typeof value === "string" ? value : "";
}

function readTemplates(value: unknown): Template[] {
  if (!isObject(value)) {
    return [];
  }
  return Object.entries(value)
    .map(([key, entry]) => {
      const fields = unpickle(entry);
      const metadata = unpickle(fields?.metadata);
      return {
        name: text(fields?.name) || key,
        version: text(fields?.version),
        origin: text(metadata?.origin),
      };
    })
    .sort((a, b) => a.name.localeCompare(b.name));
}

function readSlot(value: unknown): number {
  const options = unpickle(value);
  const slot = options?.slot;
  if (typeof slot === "number" && Number.isInteger(slot)) {
    return slot;
  }
  if (typeof slot === "string" && /^\d+$/.test(slot)) {
    return Number(slot);
  }
  return DEFAULT_SLOT;
}

function readAfter(value: unknown): AfterUpload {
  const after = unpickle(value)?.after;
  return AFTER_UPLOAD.find((option) => option === after) ?? DEFAULT_AFTER;
}

export function projectFile(project: Project): vscode.Uri {
  return vscode.Uri.joinPath(project.root, PROJECT_FILE);
}

export async function readProject(file: vscode.Uri): Promise<Project | undefined> {
  let content: string;
  try {
    content = new TextDecoder().decode(await vscode.workspace.fs.readFile(file));
  } catch {
    return undefined;
  }
  let parsed: unknown;
  try {
    parsed = JSON.parse(content);
  } catch {
    return undefined;
  }
  const state = unpickle(parsed);
  if (!state) {
    return undefined;
  }
  const root = vscode.Uri.file(path.dirname(file.fsPath));
  return {
    root,
    name: text(state.project_name) || path.basename(root.fsPath),
    target: text(state.target) || DEFAULT_TARGET,
    slot: readSlot(state.upload_options),
    after: readAfter(state.upload_options),
    templates: readTemplates(state.templates),
  };
}

export async function findProjects(): Promise<Project[]> {
  const files = await vscode.workspace.findFiles(`**/${PROJECT_FILE}`, EXCLUDE, SEARCH_LIMIT);
  const projects = await Promise.all(files.map(readProject));
  return projects
    .filter((project): project is Project => project !== undefined)
    .sort((a, b) => a.root.fsPath.localeCompare(b.root.fsPath));
}

export class Projects implements vscode.Disposable {
  private all: Project[] = [];
  private readonly changed = new vscode.EventEmitter<void>();
  readonly onDidChange = this.changed.event;

  constructor(
    private readonly state: vscode.Memento,
    private readonly activity: Activity,
    private readonly log: vscode.LogOutputChannel,
  ) {}

  get list(): readonly Project[] {
    return this.all;
  }

  get active(): Project | undefined {
    const chosen = this.state.get<string>(ACTIVE_KEY);
    return this.all.find((project) => project.root.fsPath === chosen) ?? this.all[0];
  }

  async refresh(): Promise<void> {
    this.all = await findProjects();
    await vscode.commands.executeCommand("setContext", HAS_PROJECT, this.all.length > 0);
    await vscode.commands.executeCommand("setContext", HAS_MANY_PROJECTS, this.all.length > 1);
    for (const project of this.all) {
      this.log.info(`Project: ${project.name} (${project.target}) at ${project.root.fsPath}`);
    }
    this.changed.fire();
  }

  async select(): Promise<Project | undefined> {
    const active = this.active;
    const picked = await vscode.window.showQuickPick(
      this.all.map((project) => ({
        label: project.name,
        description: vscode.workspace.asRelativePath(project.root),
        ...(project === active ? { iconPath: new vscode.ThemeIcon("check"), picked: true } : {}),
        project,
      })),
      {
        title: "Select Project",
        placeHolder: "Bromine commands use this project",
        matchOnDescription: true,
      },
    );
    if (picked) {
      await this.activate(picked.project.root.fsPath);
    }
    return picked?.project;
  }

  async activate(root: string): Promise<void> {
    if (!this.all.some((project) => project.root.fsPath === root)) {
      return;
    }
    await this.state.update(ACTIVE_KEY, root);
    this.changed.fire();
  }

  require(): Project | undefined {
    const project = this.active;
    if (!project) {
      this.activity.inform("No project open.");
    }
    return project;
  }

  dispose(): void {
    this.changed.dispose();
  }
}
