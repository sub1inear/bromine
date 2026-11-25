/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import * as vscode from "vscode";
import type { Bootstrap } from "./bootstrap";
import type { Cli } from "./cli";
import type { Projects } from "./project";

const VIEW_ID = "bromine.templates";
const QUERY_KIND = "template-query";
const DEFAULT_TARGET = "v5";
const KERNEL = "kernel";
const LOCAL_ORIGIN = "local";

export interface TemplateRow {
  readonly name: string;
  readonly version: string;
  readonly location: string;
  readonly target: string;
  readonly local: boolean;
}

export interface TemplateRef {
  readonly name: string;
  readonly version?: string;
}

export interface QueryOptions {
  readonly name?: string;
  readonly refresh?: boolean;
  readonly token?: vscode.CancellationToken;
}

function field(value: object, key: string): unknown {
  return key in value ? (value as Record<string, unknown>)[key] : undefined;
}

function templateRow(value: unknown): TemplateRow[] {
  if (typeof value !== "object" || value === null) {
    return [];
  }
  const name = field(value, "name");
  const version = field(value, "version");
  if (typeof name !== "string" || typeof version !== "string") {
    return [];
  }
  const location = field(value, "location");
  const target = field(value, "target");
  return [
    {
      name,
      version,
      location: typeof location === "string" ? location : "",
      target: typeof target === "string" ? target : "",
      local: field(value, "local") === true,
    },
  ];
}

export function isTemplateRef(value: unknown): value is TemplateRef {
  if (typeof value !== "object" || value === null) {
    return false;
  }
  const version = field(value, "version");
  return (
    typeof field(value, "name") === "string" &&
    (version === undefined || typeof version === "string")
  );
}

export function templateSpec(template: TemplateRef): string {
  return template.version ? `${template.name}@${template.version}` : template.name;
}

export async function queryTemplates(
  cli: Cli,
  target: string,
  options: QueryOptions = {},
): Promise<TemplateRow[]> {
  const args = [
    "conductor",
    "query-templates",
    ...(options.refresh ? ["--force-refresh"] : []),
    "--target",
    target,
    ...(options.name ? [options.name] : []),
  ];
  const outcome = await cli.runChecked(args, options.token ? { token: options.token } : {});
  const data = outcome.results.get(QUERY_KIND);
  return Array.isArray(data) ? data.flatMap(templateRow) : [];
}

type Node =
  | { readonly kind: "template"; readonly name: string; readonly rows: readonly TemplateRow[] }
  | {
      readonly kind: "version";
      readonly name: string;
      readonly version: string;
      readonly row: TemplateRow;
    };

class Tree implements vscode.TreeDataProvider<Node> {
  private readonly changed = new vscode.EventEmitter<undefined>();
  readonly onDidChangeTreeData = this.changed.event;
  private rows: Promise<readonly TemplateRow[]> | undefined;
  private target = "";
  private force = false;
  view: vscode.TreeView<Node> | undefined;

  constructor(
    private readonly cli: Cli,
    private readonly bootstrap: Bootstrap,
    private readonly projects: Projects,
  ) {}

  update(refresh: boolean): void {
    const target = this.projects.active?.target ?? DEFAULT_TARGET;
    if (refresh || target !== this.target) {
      this.rows = undefined;
      this.force = refresh;
    }
    this.changed.fire(undefined);
  }

  async getChildren(node?: Node): Promise<Node[]> {
    if (node) {
      return node.kind === "template"
        ? node.rows.map((row) => ({ kind: "version", name: node.name, version: row.version, row }))
        : [];
    }
    const rows = await this.load();
    const names = [...new Set(rows.map((row) => row.name))].sort((a, b) => {
      if (a === KERNEL || b === KERNEL) {
        return a === KERNEL ? -1 : b === KERNEL ? 1 : 0;
      }
      return a.localeCompare(b, undefined, { sensitivity: "base" });
    });
    return names.map((name) => ({
      kind: "template",
      name,
      rows: rows.filter((row) => row.name === name),
    }));
  }

  getTreeItem(node: Node): vscode.TreeItem {
    const installed = this.projects.active?.templates.find((t) => t.name === node.name);
    if (node.kind === "template") {
      const item = new vscode.TreeItem(node.name, vscode.TreeItemCollapsibleState.Collapsed);
      const newest = node.rows[0]?.version ?? "";
      item.description = installed ? `${installed.version} installed` : newest;
      item.tooltip = node.rows[0]?.location ?? "";
      item.iconPath = new vscode.ThemeIcon(installed ? "pass-filled" : "package");
      item.contextValue = installed ? "template.installed" : "template";
      return item;
    }
    const { row } = node;
    const item = new vscode.TreeItem(row.version);
    const current = installed?.version === row.version;
    const origin = row.location === LOCAL_ORIGIN ? "" : row.location;
    item.description = [origin, row.local ? "cached" : "", current ? "installed" : ""]
      .filter(Boolean)
      .join(", ");
    item.iconPath = new vscode.ThemeIcon(current ? "check" : row.local ? "archive" : "cloud");
    item.contextValue = current ? "templateVersion.installed" : "templateVersion";
    return item;
  }

  private load(): Promise<readonly TemplateRow[]> {
    if (this.rows) {
      return this.rows;
    }
    const refresh = this.force;
    this.force = false;
    this.setMessage(undefined);
    this.target = this.projects.active?.target ?? DEFAULT_TARGET;
    const target = this.target;
    const rows = (async (): Promise<readonly TemplateRow[]> => {
      try {
        await this.bootstrap.ready();
        const found = await queryTemplates(this.cli, target, { refresh });
        this.setMessage(found.length ? undefined : `No ${target} templates found`);
        return found;
      } catch (error) {
        this.setMessage(`Could not list templates: ${String(error)}`);
        this.rows = undefined;
        return [];
      }
    })();
    this.rows = rows;
    return rows;
  }

  private setMessage(message: string | undefined): void {
    if (this.view) {
      this.view.message = message ?? "";
    }
  }
}

export function createTemplatesView(
  cli: Cli,
  bootstrap: Bootstrap,
  projects: Projects,
): vscode.Disposable[] {
  const tree = new Tree(cli, bootstrap, projects);
  const view = vscode.window.createTreeView(VIEW_ID, { treeDataProvider: tree });
  tree.view = view;
  return [
    view,
    projects.onDidChange(() => {
      tree.update(false);
    }),
    vscode.commands.registerCommand("bromine.refreshTemplates", () => {
      tree.update(true);
    }),
  ];
}
