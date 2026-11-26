/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import * as vscode from "vscode";
import { projectFile, type Projects } from "./project";
import {
  AFTER_UPLOAD,
  DEFAULT_AFTER,
  DEFAULT_DESCRIPTION,
  DEFAULT_ICON,
  type FromWebview,
  ICONS,
  type ProjectField,
  type ProjectSettings,
  SLOTS,
  type TemplateView,
} from "./protocol";
import { isMessage, post, runCommand, webviewHtml, webviewOptions } from "./webview";

const VIEW_TYPE = "bromine.projectEditor";
const PICKLE_STATE = "py/state";
const UPLOAD_OPTIONS = "upload_options";
const DEFAULT_INDENT = 4;
const INDENT = /^[ \t]+(?=")/m;
const DEFAULT_SLOT = 1;

type Fields = Record<string, unknown>;

function isFields(value: unknown): value is Fields {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function stateOf(document: Fields): Fields {
  const state = document[PICKLE_STATE];
  return isFields(state) ? state : document;
}

function text(value: unknown, fallback: string): string {
  return typeof value === "string" ? value : fallback;
}

function templates(value: unknown): TemplateView[] {
  if (!isFields(value)) {
    return [];
  }
  return Object.entries(value).map(([key, entry]) => {
    const fields = isFields(entry) ? stateOf(entry) : {};
    const metadata = isFields(fields.metadata) ? stateOf(fields.metadata) : {};
    return {
      name: text(fields.name, key),
      version: text(fields.version, ""),
      origin: text(metadata.origin, ""),
    };
  });
}

function settings(source: string): ProjectSettings {
  let parsed: unknown;
  try {
    parsed = JSON.parse(source);
  } catch (error) {
    const detail = error instanceof Error ? error.message : String(error);
    return {
      error: `project.pros is not valid JSON: ${detail}`,
      name: "",
      description: DEFAULT_DESCRIPTION,
      slot: DEFAULT_SLOT,
      icon: DEFAULT_ICON,
      after: DEFAULT_AFTER,
      target: "",
      templates: [],
    };
  }
  const state = isFields(parsed) ? stateOf(parsed) : {};
  const options = isFields(state[UPLOAD_OPTIONS]) ? stateOf(state[UPLOAD_OPTIONS]) : {};
  const slot = Number(options.slot);
  return {
    name: text(state.project_name, ""),
    description: text(options.description, DEFAULT_DESCRIPTION),
    slot: SLOTS.includes(slot) ? slot : DEFAULT_SLOT,
    icon: ICONS.find((icon) => icon === options.icon) ?? DEFAULT_ICON,
    after: AFTER_UPLOAD.find((after) => after === options.after) ?? DEFAULT_AFTER,
    target: text(state.target, ""),
    templates: templates(state.templates),
  };
}

function valid(field: ProjectField, value: string | number): boolean {
  switch (field) {
    case "slot":
      return SLOTS.includes(Number(value));
    case "icon":
      return ICONS.includes(String(value));
    case "after":
      return AFTER_UPLOAD.some((after) => after === value);
    default:
      return typeof value === "string";
  }
}

function indentOf(source: string): string | number {
  return INDENT.exec(source)?.[0] ?? DEFAULT_INDENT;
}

export class ProjectEditor implements vscode.CustomTextEditorProvider, vscode.Disposable {
  private readonly registration: vscode.Disposable;
  private readonly command: vscode.Disposable;

  constructor(
    private readonly extension: vscode.Uri,
    private readonly projects: Projects,
  ) {
    this.registration = vscode.window.registerCustomEditorProvider(VIEW_TYPE, this);
    this.command = vscode.commands.registerCommand("bromine.projectSettings", (arg: unknown) =>
      this.open(arg),
    );
  }

  dispose(): void {
    this.registration.dispose();
    this.command.dispose();
  }

  resolveCustomTextEditor(document: vscode.TextDocument, panel: vscode.WebviewPanel): void {
    panel.webview.options = webviewOptions(this.extension);
    panel.webview.html = webviewHtml(panel.webview, this.extension, "settings");
    const update = (): void => {
      post(panel.webview, { type: "settings", settings: settings(document.getText()) });
    };
    const changed = vscode.workspace.onDidChangeTextDocument((event) => {
      if (event.document.uri.toString() === document.uri.toString()) {
        update();
      }
    });
    panel.onDidDispose(() => {
      changed.dispose();
    });
    panel.webview.onDidReceiveMessage((message: unknown) => {
      if (!isMessage(message)) {
        return;
      }
      switch (message.type) {
        case "ready":
          update();
          return;
        case "set":
          void this.set(document, message);
          return;
        case "command":
          if (message.command === "bromine.openProjectText") {
            void vscode.commands.executeCommand("vscode.openWith", document.uri, "default");
          } else {
            runCommand(message);
          }
          return;
      }
    });
  }

  private async open(arg: unknown): Promise<void> {
    const root = typeof arg === "string" ? arg : undefined;
    const project = root
      ? this.projects.list.find((found) => found.root.fsPath === root)
      : this.projects.require();
    if (project) {
      await vscode.commands.executeCommand("vscode.openWith", projectFile(project), VIEW_TYPE);
    }
  }

  private async set(
    document: vscode.TextDocument,
    message: Extract<FromWebview, { type: "set" }>,
  ): Promise<void> {
    if (!valid(message.field, message.value)) {
      return;
    }
    const source = document.getText();
    let parsed: unknown;
    try {
      parsed = JSON.parse(source);
    } catch {
      return;
    }
    if (!isFields(parsed)) {
      return;
    }
    const state = stateOf(parsed);
    if (message.field === "name") {
      state.project_name = message.value;
    } else {
      const options = isFields(state[UPLOAD_OPTIONS]) ? stateOf(state[UPLOAD_OPTIONS]) : {};
      options[message.field] = message.field === "slot" ? Number(message.value) : message.value;
      if (!isFields(state[UPLOAD_OPTIONS])) {
        state[UPLOAD_OPTIONS] = options;
      }
    }
    const ending = source.endsWith("\n") ? "\n" : "";
    const edit = new vscode.WorkspaceEdit();
    edit.replace(
      document.uri,
      new vscode.Range(0, 0, document.lineCount, 0),
      JSON.stringify(parsed, null, indentOf(source)) + ending,
    );
    if (await vscode.workspace.applyEdit(edit)) {
      await document.save();
    }
  }
}
