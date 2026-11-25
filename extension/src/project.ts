/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import * as path from "node:path";
import * as vscode from "vscode";

export const PROJECT_FILE = "project.pros";
const PICKLE_STATE = "py/state";
const DEFAULT_TARGET = "v5";
const EXCLUDE = "**/{node_modules,bin,.d}/**";
const SEARCH_LIMIT = 64;

export interface Project {
  readonly root: vscode.Uri;
  readonly name: string;
  readonly target: string;
}

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export async function readProject(file: vscode.Uri): Promise<Project | undefined> {
  let text: string;
  try {
    text = new TextDecoder().decode(await vscode.workspace.fs.readFile(file));
  } catch {
    return undefined;
  }
  let parsed: unknown;
  try {
    parsed = JSON.parse(text);
  } catch {
    return undefined;
  }
  if (!isObject(parsed)) {
    return undefined;
  }
  const state = isObject(parsed[PICKLE_STATE]) ? parsed[PICKLE_STATE] : parsed;
  const root = vscode.Uri.file(path.dirname(file.fsPath));
  const name = typeof state.project_name === "string" ? state.project_name : "";
  const target = typeof state.target === "string" ? state.target : DEFAULT_TARGET;
  return { root, name: name || path.basename(root.fsPath), target };
}

export async function findProjects(): Promise<Project[]> {
  const files = await vscode.workspace.findFiles(`**/${PROJECT_FILE}`, EXCLUDE, SEARCH_LIMIT);
  const projects = await Promise.all(files.map(readProject));
  return projects
    .filter((project): project is Project => project !== undefined)
    .sort((a, b) => a.root.fsPath.localeCompare(b.root.fsPath));
}
