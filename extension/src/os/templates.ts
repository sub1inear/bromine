/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import * as vscode from "vscode";
import type { Bootstrap } from "./bootstrap";
import type { Cli } from "../shared/cli";
import type { Projects } from "./project";
import {
  type CatalogEntry,
  type CatalogState,
  isBromine,
  KERNEL,
  LIBLVGL,
  type Versioned,
} from "./protocol";
import {
  isMessage,
  logoUri,
  openLink,
  post,
  runCommand,
  webviewHtml,
  webviewOptions,
} from "./webview";

const VIEW_ID = "bromine.templates";
const QUERY_KIND = "template-query";
export const PROJECT_REPORT = "project-report";
const DEFAULT_TARGET = "v5";
const ORIGIN_OPTION = "origin";
const BROMINE_LOGO = "bromine";
const PROS_LOGO = "pros";

interface Known {
  readonly description: string;
  readonly homepage: string;
  readonly logo?: string;
}

const KNOWN: Readonly<Record<string, Known>> = {
  [KERNEL]: {
    description: "Rewritten PROS kernel and API",
    homepage: "https://github.com/sub1inear/bromine-os",
  },
  [LIBLVGL]: {
    description: "Light and Versatile Graphics Library",
    homepage: "https://github.com/sub1inear/bromine-os",
    logo: "lvgl",
  },
  LemLib: {
    description: "An easy to use and feature-rich PROS template for the Vex V5",
    homepage: "https://github.com/LemLib/LemLib",
    logo: "lemlib",
  },
  "EZ-Template": {
    description:
      "Simple plug-and-play PROS template that handles drive base functions for VEX robots",
    homepage: "https://github.com/EZ-Robotics/EZ-Template",
  },
  robodash: {
    description: "A GUI toolkit for PROS 4",
    homepage: "https://github.com/unwieldycat/robodash",
  },
  ARMS: {
    description: "The ARMS library packaged for easy distribution with PROS",
    homepage: "https://github.com/purduesigbots/ARMS",
  },
  okapilib: {
    description: "A PROS library for programming VEX robots",
    homepage: "https://github.com/OkapiLib/OkapiLib",
  },
};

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
  readonly origin?: string;
}

export interface QueryOptions {
  readonly name?: string;
  readonly refresh?: boolean;
  readonly token?: vscode.CancellationToken;
}

export interface Upgrade {
  readonly name: string;
  readonly version: string;
}

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function templateRow(value: unknown): TemplateRow[] {
  if (!isObject(value)) {
    return [];
  }
  const { name, version, location, target } = value;
  if (typeof name !== "string" || typeof version !== "string") {
    return [];
  }
  return [
    {
      name,
      version,
      location: typeof location === "string" ? location : "",
      target: typeof target === "string" ? target : "",
      local: value.local === true,
    },
  ];
}

export function isTemplateRef(value: unknown): value is TemplateRef {
  if (!isObject(value)) {
    return false;
  }
  const optional = (key: string): boolean =>
    value[key] === undefined || typeof value[key] === "string";
  return typeof value.name === "string" && optional("version") && optional("origin");
}

export function templateSpec(template: TemplateRef): string {
  return template.version ? `${template.name}@${template.version}` : template.name;
}

export function templateArgs(template: TemplateRef): string[] {
  const spec = templateSpec(template);
  return template.origin ? [spec, `--${ORIGIN_OPTION}=${template.origin}`] : [spec];
}

export function parseUpgrades(data: unknown): Upgrade[] {
  const project = isObject(data) ? data.project : undefined;
  const templates = isObject(project) ? project.templates : undefined;
  if (!Array.isArray(templates)) {
    return [];
  }
  return templates.flatMap((template: unknown): Upgrade[] => {
    if (!isObject(template)) {
      return [];
    }
    const { name, upgrades } = template;
    const newest: unknown = Array.isArray(upgrades) ? upgrades[0] : undefined;
    return typeof name === "string" && typeof newest === "string"
      ? [{ name, version: newest }]
      : [];
  });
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

function kernelLogo(template: Versioned | undefined): string | undefined {
  if (!template) {
    return undefined;
  }
  return isBromine(template) ? BROMINE_LOGO : PROS_LOGO;
}

function compareNames(a: string, b: string): number {
  const rank = (name: string): number => [KERNEL, LIBLVGL].indexOf(name) >>> 0;
  return rank(a) - rank(b) || a.localeCompare(b, undefined, { sensitivity: "base" });
}

export class Catalog implements vscode.WebviewViewProvider, vscode.Disposable {
  private view: vscode.WebviewView | undefined;
  private rows: readonly TemplateRow[] = [];
  private loading = false;
  private error: string | undefined;
  private target = "";
  private readonly disposables: vscode.Disposable[] = [];

  constructor(
    private readonly extension: vscode.Uri,
    private readonly cli: Cli,
    private readonly bootstrap: Bootstrap,
    private readonly projects: Projects,
  ) {
    this.disposables.push(
      vscode.window.registerWebviewViewProvider(VIEW_ID, this),
      projects.onDidChange(() => {
        const target = projects.active?.target ?? DEFAULT_TARGET;
        if (target !== this.target) {
          void this.load(false);
        } else {
          this.send();
        }
      }),
      vscode.commands.registerCommand("bromine.refreshTemplates", () => this.load(true)),
    );
  }

  resolveWebviewView(view: vscode.WebviewView): void {
    this.view = view;
    view.webview.options = webviewOptions(this.extension);
    view.webview.html = webviewHtml(view.webview, this.extension, "catalog");
    view.onDidDispose(() => {
      this.view = undefined;
    });
    view.webview.onDidReceiveMessage((message: unknown) => {
      if (!isMessage(message)) {
        return;
      }
      if (message.type === "ready") {
        if (this.rows.length === 0 && !this.loading) {
          void this.load(false);
        }
        this.send();
      } else if (message.type === "open") {
        openLink(message);
      } else {
        runCommand(message);
      }
    });
  }

  dispose(): void {
    for (const disposable of this.disposables) {
      disposable.dispose();
    }
  }

  private async load(refresh: boolean): Promise<void> {
    this.target = this.projects.active?.target ?? DEFAULT_TARGET;
    const target = this.target;
    this.loading = true;
    this.error = undefined;
    this.send();
    try {
      await this.bootstrap.ready();
      const rows = await queryTemplates(this.cli, target, { refresh });
      if (target === this.target) {
        this.rows = rows;
      }
    } catch (error) {
      this.error = error instanceof Error ? error.message : String(error);
    } finally {
      this.loading = false;
      this.send();
    }
  }

  private send(): void {
    if (this.view) {
      post(this.view.webview, { type: "catalog", state: this.state() });
    }
  }

  private state(): CatalogState {
    const project = this.projects.active;
    const names = [...new Set(this.rows.map((row) => row.name))].sort(compareNames);
    const entries = names.map((name): CatalogEntry => {
      const versions = this.rows
        .filter((row) => row.name === name)
        .map((row) => ({ version: row.version, origin: row.location, cached: row.local }))
        .sort((a, b) => Number(isBromine(b)) - Number(isBromine(a)));
      const installed = project?.templates.find((template) => template.name === name);
      const known = KNOWN[name];
      const logo = name === KERNEL ? kernelLogo(installed ?? versions[0]) : known?.logo;
      return {
        name,
        versions,
        ...(known ?? {}),
        ...(logo && this.view ? { logo: logoUri(this.view.webview, this.extension, logo) } : {}),
        ...(installed ? { installed } : {}),
      };
    });
    return {
      loading: this.loading,
      target: this.target || DEFAULT_TARGET,
      entries,
      ...(this.error ? { error: this.error } : {}),
      ...(project ? { project: project.name } : {}),
    };
  }
}
