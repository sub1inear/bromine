/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import * as vscode from "vscode";
import type { Bootstrap } from "./bootstrap";
import type { BuildOutput } from "./build";
import type { Cli, CliRecord, RunOutcome } from "./cli";
import { isSlotRef, nodePort } from "./brain";
import type { Devices } from "./device";
import type { Project, Projects, Template } from "./project";
import { BROMINE_ORIGIN, isBromine, KERNEL, LIBLVGL } from "./protocol";
import {
  isTemplateRef,
  parseUpgrades,
  PROJECT_REPORT,
  queryTemplates,
  templateArgs,
  type TemplateRef,
  type TemplateRow,
  templateSpec,
} from "./templates";

const SHOW_OUTPUT = "Show Output";
const STATUS_TIMEOUT = 5000;
const PERCENT = 100;
const CAPTURE_FILE = "capture.png";
const TEAM_NUMBER_LIMIT = 7;
const ROBOT_NAME_LIMIT = 16;
const END_OF_OPTIONS = "--";
const DEFAULT_TARGET = "v5";
const TARGETS = [DEFAULT_TARGET, "cortex"];
const LATEST = "latest";
const SWITCHED_TEMPLATES = [KERNEL, LIBLVGL];
const DEPOT_EXTENSION = ".json";
const INVALID_NAME = /[<>:"/\\|?*]/;
const RESERVED_NAMES = [".", ".."];
const DOCTOR_KIND = "doctor";
const SECTION = "bromine";
const SAVE_SETTING = "build.saveFiles";
const TERMINAL_SETTING = "upload.openTerminal";
const DOCTOR_ICONS: Readonly<Record<string, string>> = {
  ok: "pass",
  skipped: "circle-slash",
  warning: "warning",
  error: "error",
};

export interface CommandHooks {
  readonly deviceChanged: (port?: string) => void;
  readonly openTerminal: () => Promise<void>;
}

interface TaskOptions {
  readonly project?: Project;
  readonly build?: boolean;
}

interface Variable {
  readonly key: string;
  readonly title: string;
  readonly limit: number;
}

const TEAM_NUMBER: Variable = { key: "teamnumber", title: "Team Number", limit: TEAM_NUMBER_LIMIT };
const ROBOT_NAME: Variable = { key: "robotname", title: "Robot Name", limit: ROBOT_NAME_LIMIT };

function progressMessage(title: string, record: CliRecord & { type: "progress" }): string {
  const verb = title.split(" ", 1)[0] ?? "";
  let task = record.task;
  if (verb && task.startsWith(`${verb} `)) {
    const rest = task.slice(verb.length + 1);
    task = rest.charAt(0).toUpperCase() + rest.slice(1);
  }
  if (!record.total) {
    return task;
  }
  const percent = Math.min(PERCENT, Math.floor((record.done / record.total) * PERCENT));
  return `${task} ${String(percent)}%`;
}

function parseUrl(text: string): URL | undefined {
  try {
    return new URL(text.trim());
  } catch {
    return undefined;
  }
}

function rowTemplate(row: TemplateRow): Template {
  return { name: row.name, version: row.version, origin: row.location };
}

function newestBromine(rows: readonly TemplateRow[], name: string): Template | undefined {
  const found = rows.map(rowTemplate).filter((row) => row.name === name && isBromine(row));
  return found.find((row) => row.origin === BROMINE_ORIGIN) ?? found[0];
}

function switchable(template: Template): boolean {
  return SWITCHED_TEMPLATES.includes(template.name) && !isBromine(template);
}

export function usesProsKernel(project: Project): boolean {
  const kernel = project.templates.find((template) => template.name === KERNEL);
  return kernel !== undefined && !isBromine(kernel);
}

function done(message: string): void {
  vscode.window.setStatusBarMessage(`$(check) ${message}`, STATUS_TIMEOUT);
}

export class Commands implements vscode.Disposable {
  private busy: string | undefined;
  private readonly busyChanged = new vscode.EventEmitter<void>();
  readonly onDidChangeBusy = this.busyChanged.event;

  constructor(
    private readonly cli: Cli,
    private readonly bootstrap: Bootstrap,
    private readonly projects: Projects,
    private readonly output: BuildOutput,
    private readonly devices: Devices,
    private readonly hooks: CommandHooks,
    private readonly log: vscode.LogOutputChannel,
  ) {}

  get current(): string | undefined {
    return this.busy;
  }

  dispose(): void {
    this.busyChanged.dispose();
  }

  register(): vscode.Disposable[] {
    const commands: Readonly<Record<string, (node?: unknown) => Promise<unknown>>> = {
      "bromine.build": () => this.withProject("Build", (project) => this.build(project)),
      "bromine.clean": () => this.withProject("Clean", (project) => this.clean(project)),
      "bromine.upload": (node) =>
        this.withProject("Upload", (project) => this.upload(project, nodePort(node))),
      "bromine.buildUpload": (node) =>
        this.withProject("Build & Upload", async (project) => {
          if (await this.build(project)) {
            await this.upload(project, nodePort(node));
          }
        }),
      "bromine.run": (node) =>
        isSlotRef(node)
          ? this.guard("Run", () => this.run(node.slot, node.port))
          : this.withProject("Run", (project) => this.run(project.slot, nodePort(node))),
      "bromine.stop": (node) => this.guard("Stop", () => this.stop(nodePort(node))),
      "bromine.removeProgram": (node) =>
        isSlotRef(node) ? this.removeProgram(node.slot, node.port) : Promise.resolve(),
      "bromine.capture": (node) => this.capture(nodePort(node)),
      "bromine.setTeamNumber": (node) => this.setVariable(TEAM_NUMBER, nodePort(node)),
      "bromine.setRobotName": (node) => this.setVariable(ROBOT_NAME, nodePort(node)),
      "bromine.doctor": () => this.guard("Check Installation", () => this.doctor()),
      "bromine.infoProject": () => this.info(),
      "bromine.upgradeProject": () =>
        this.withProject("Upgrade Project", (project) => this.upgrade(project)),
      "bromine.resetConductor": () => this.resetConductor(),
      "bromine.newProject": () => this.newProject(),
      "bromine.installTemplate": (node) =>
        this.withProject("Install Template", (project) =>
          this.install(project, isTemplateRef(node) ? node : undefined),
        ),
      "bromine.uninstallTemplate": (node) =>
        this.withProject("Uninstall Template", (project) =>
          this.uninstall(project, isTemplateRef(node) ? node : undefined),
        ),
      "bromine.selectProject": (node) =>
        typeof node === "string" ? this.projects.activate(node) : this.projects.select(),
      "bromine.switchKernel": () =>
        this.withProject("Switch to Bromine kernel", (project) => this.switchKernel(project)),
      "bromine.addDepot": () => this.addDepot(),
      "bromine.openFolder": async () => vscode.commands.executeCommand("vscode.openFolder"),
    };
    return Object.entries(commands).map(([id, handler]) =>
      vscode.commands.registerCommand(id, handler),
    );
  }

  buildProject(project: Project): Promise<void> {
    return this.guard("Build", () => this.build(project));
  }

  switchProject(project: Project): Promise<void> {
    return this.guard("Switch to Bromine kernel", () => this.switchKernel(project));
  }

  private async guard(title: string, action: () => Promise<unknown>): Promise<void> {
    if (this.busy) {
      void vscode.window.showInformationMessage(`Wait for ${this.busy} to finish first.`);
      return;
    }
    this.busy = title;
    this.busyChanged.fire();
    try {
      await this.bootstrap.ready();
      await action();
    } finally {
      this.busy = undefined;
      this.busyChanged.fire();
    }
  }

  private withProject(title: string, action: (project: Project) => Promise<unknown>) {
    const project = this.projects.require();
    return project ? this.guard(title, () => action(project)) : Promise.resolve();
  }

  private async task(
    title: string,
    args: readonly string[],
    options: TaskOptions = {},
  ): Promise<RunOutcome | undefined> {
    const outcome = await vscode.window.withProgress(
      { location: vscode.ProgressLocation.Notification, title, cancellable: true },
      async (progress, token) => {
        const onRecord = (record: CliRecord): void => {
          if (record.type === "progress") {
            progress.report({ message: progressMessage(title, record) });
          } else if (record.type === "output") {
            if (options.build) {
              this.output.line(record.text);
            } else {
              this.log.info(record.text);
            }
          }
        };
        const run = await this.cli.run(args, {
          ...(options.project ? { cwd: options.project.root.fsPath } : {}),
          token,
          onRecord,
        });
        return token.isCancellationRequested ? undefined : run;
      },
    );
    if (!outcome) {
      return undefined;
    }
    if (outcome.code !== 0) {
      const detail = outcome.errors.at(-1) ?? `exited with code ${String(outcome.code)}`;
      void vscode.window
        .showErrorMessage(`${title} failed: ${detail}`, SHOW_OUTPUT)
        .then((choice) => {
          if (choice === SHOW_OUTPUT) {
            if (options.build) {
              this.output.show();
            } else {
              this.log.show();
            }
          }
        });
      return undefined;
    }
    return outcome;
  }

  private async port(node: string | undefined): Promise<string[] | undefined> {
    return node ? [node] : this.devices.choose();
  }

  private async save(project: Project): Promise<void> {
    if (!vscode.workspace.getConfiguration(SECTION).get<boolean>(SAVE_SETTING, true)) {
      return;
    }
    const root = project.root.fsPath + path.sep;
    await Promise.all(
      vscode.workspace.textDocuments
        .filter((document) => document.isDirty && document.uri.fsPath.startsWith(root))
        .map((document) => document.save()),
    );
  }

  private async make(project: Project, title: string, targets: readonly string[]) {
    await this.save(project);
    this.output.start(project.root, `${title}: ${project.root.fsPath}`);
    return this.task(title, ["make", "--project", project.root.fsPath, ...targets], {
      project,
      build: true,
    });
  }

  private async build(project: Project): Promise<boolean> {
    const outcome = await this.make(project, `Building ${project.name}`, []);
    if (outcome) {
      done(`Built ${project.name}`);
    }
    return outcome !== undefined;
  }

  private async clean(project: Project): Promise<void> {
    if (await this.make(project, `Cleaning ${project.name}`, ["clean"])) {
      done(`Cleaned ${project.name}`);
    }
  }

  private async upload(project: Project, node?: string): Promise<void> {
    const port = await this.port(node);
    if (!port) {
      return;
    }
    const args = ["upload", project.root.fsPath, ...port];
    if (await this.task(`Uploading ${project.name}`, args, { project })) {
      done(`Uploaded ${project.name}`);
      this.hooks.deviceChanged(port[0]);
      if (vscode.workspace.getConfiguration(SECTION).get<boolean>(TERMINAL_SETTING, false)) {
        void this.hooks.openTerminal();
      }
    }
  }

  private async run(slot: number, node?: string): Promise<void> {
    const port = await this.port(node);
    if (!port) {
      return;
    }
    const args = ["v5", "run", String(slot), ...port];
    if (await this.task(`Running slot ${String(slot)}`, args)) {
      done(`Running slot ${String(slot)}`);
    }
  }

  private async stop(node?: string): Promise<void> {
    const port = await this.port(node);
    if (!port) {
      return;
    }
    if (await this.task("Stopping program", ["v5", "stop", ...port])) {
      done("Stopped program");
    }
  }

  private async removeProgram(slot: number, node: string): Promise<void> {
    const confirm = "Remove";
    const choice = await vscode.window.showWarningMessage(
      `Remove the program in slot ${String(slot)}?`,
      { modal: true },
      confirm,
    );
    if (choice !== confirm) {
      return;
    }
    await this.guard("Remove Program", async () => {
      const args = ["v5", "rm-program", String(slot), node];
      if (await this.task(`Removing slot ${String(slot)}`, args)) {
        done(`Removed slot ${String(slot)}`);
        this.hooks.deviceChanged(node);
      }
    });
  }

  private async doctor(): Promise<void> {
    const project = this.projects.active;
    const args = ["doctor", ...(project ? ["--project", project.root.fsPath] : [])];
    const outcome = await vscode.window.withProgress(
      { location: vscode.ProgressLocation.Notification, title: "Checking installation" },
      () => this.cli.run(args),
    );
    const rows: unknown = outcome.results.get(DOCTOR_KIND);
    const items = (Array.isArray(rows) ? (rows as unknown[]) : []).flatMap((row) => {
      if (typeof row !== "object" || row === null) {
        return [];
      }
      const field = (key: string): string => {
        const value: unknown = (row as Record<string, unknown>)[key];
        return typeof value === "string" ? value : "";
      };
      const status = field("status");
      return [
        {
          label: field("name"),
          description: status,
          detail: field("detail"),
          iconPath: new vscode.ThemeIcon(DOCTOR_ICONS[status] ?? "info"),
        },
      ];
    });
    if (items.length === 0) {
      void vscode.window.showErrorMessage(
        `Check Installation failed: ${outcome.errors.at(-1) ?? "no report"}`,
      );
      return;
    }
    await vscode.window.showQuickPick(items, {
      title: outcome.code === 0 ? "Bromine installation" : "Bromine installation: problems found",
      matchOnDetail: true,
    });
  }

  private async capture(node?: string): Promise<void> {
    const folder =
      this.projects.active?.root ??
      vscode.workspace.workspaceFolders?.[0]?.uri ??
      vscode.Uri.file(os.homedir());
    const target = await vscode.window.showSaveDialog({
      title: "Save Brain Screen Capture",
      defaultUri: vscode.Uri.joinPath(folder, CAPTURE_FILE),
      filters: { PNG: ["png"] },
    });
    if (!target) {
      return;
    }
    await this.guard("Capture", async () => {
      const port = await this.port(node);
      if (!port) {
        return;
      }
      const args = ["v5", "capture", target.fsPath, ...port, "--force"];
      if (await this.task("Capturing brain screen", args)) {
        await vscode.commands.executeCommand("vscode.open", target);
      }
    });
  }

  private async setVariable(variable: Variable, node?: string): Promise<void> {
    const value = await vscode.window.showInputBox({
      title: `Set ${variable.title}`,
      prompt: `Up to ${String(variable.limit)} characters`,
      validateInput: (text) => {
        if (!text) {
          return `Enter a ${variable.title.toLowerCase()}`;
        }
        return Array.from(text).length > variable.limit
          ? `At most ${String(variable.limit)} characters`
          : undefined;
      },
    });
    if (!value) {
      return;
    }
    await this.guard(`Set ${variable.title}`, async () => {
      const port = await this.port(node);
      if (!port) {
        return;
      }
      const args = ["v5", "set-variable", variable.key, END_OF_OPTIONS, value, ...port];
      if (await this.task(`Setting ${variable.title.toLowerCase()}`, args)) {
        this.hooks.deviceChanged(port[0]);
        void vscode.window.showInformationMessage(`${variable.title} set to ${value}`);
      }
    });
  }

  private async info(): Promise<void> {
    const project = this.projects.require();
    if (!project) {
      return;
    }
    const templates = project.templates
      .map((template) => `${template.name} ${template.version}`)
      .join(", ");
    await vscode.window.showInformationMessage(
      `${project.name} (${project.target}): ${templates || "no templates"}`,
    );
  }

  private async upgrade(project: Project): Promise<void> {
    const root = project.root.fsPath;
    const report = await this.task(
      "Checking for upgrades",
      ["conductor", "info-project", "--ls-upgrades", "--project", root],
      { project },
    );
    if (!report) {
      return;
    }
    const available = parseUpgrades(report.results.get(PROJECT_REPORT));
    if (available.length === 0) {
      void vscode.window.showInformationMessage(`${project.name} is up to date`);
      return;
    }
    const list = available.map((upgrade) => `${upgrade.name} ${upgrade.version}`).join(", ");
    const confirm = "Upgrade";
    const choice = await vscode.window.showWarningMessage(
      `Upgrade ${project.name} to ${list}? There may be breaking changes.`,
      { modal: true },
      confirm,
    );
    if (choice !== confirm) {
      return;
    }
    if (
      await this.task(`Upgrading ${project.name}`, ["conductor", "upgrade", "--project", root], {
        project,
      })
    ) {
      await this.projects.refresh();
      void vscode.window.showInformationMessage(`Upgraded ${project.name} to ${list}`);
    }
  }

  private async addDepot(): Promise<void> {
    const url = await vscode.window.showInputBox({
      title: "Add Depot",
      prompt: "Depot URL",
      placeHolder: "https://example.com/depot.json",
      ignoreFocusOut: true,
      validateInput: (text) =>
        parseUrl(text) ? undefined : "Enter a full URL, starting with https://",
    });
    if (!url) {
      return;
    }
    const suggested = path.basename(parseUrl(url)?.pathname ?? "", DEPOT_EXTENSION);
    const name = (
      await vscode.window.showInputBox({
        title: "Add Depot",
        prompt: "Depot name",
        value: suggested,
        ignoreFocusOut: true,
        validateInput: (text) => (text.trim() ? undefined : "Enter a name"),
      })
    )?.trim();
    if (!name) {
      return;
    }
    await this.guard("Add Depot", async () => {
      if (await this.task(`Adding ${name}`, ["conductor", "add-depot", name, url.trim()])) {
        done(`Added depot ${name}`);
        await vscode.commands.executeCommand("bromine.refreshTemplates");
      }
    });
  }

  private async resetConductor(): Promise<void> {
    const confirm = "Reset";
    const choice = await vscode.window.showWarningMessage(
      "Reset Conductor?",
      {
        modal: true,
        detail:
          "This deletes every depot and downloaded template. Creating a project afterwards needs an internet connection.",
      },
      confirm,
    );
    if (choice !== confirm) {
      return;
    }
    await this.guard("Reset Conductor", async () => {
      if (await this.task("Resetting conductor", ["conductor", "reset", "--force"])) {
        void vscode.window.showInformationMessage("Conductor reset");
      }
    });
  }

  private async newProject(): Promise<void> {
    const workspace = vscode.workspace.workspaceFolders?.[0]?.uri;
    const folders = await vscode.window.showOpenDialog({
      title: "Choose where to create the project",
      openLabel: "Select Folder",
      canSelectFolders: true,
      canSelectFiles: false,
      canSelectMany: false,
      ...(workspace ? { defaultUri: workspace } : {}),
    });
    const parent = folders?.[0];
    if (!parent) {
      return;
    }
    const entered = await vscode.window.showInputBox({
      title: "New Project",
      prompt: "Project name",
      placeHolder: "my-project",
      ignoreFocusOut: true,
      validateInput: (text) => {
        const trimmed = text.trim();
        if (!trimmed) {
          return "Enter a project name";
        }
        if (INVALID_NAME.test(trimmed) || RESERVED_NAMES.includes(trimmed)) {
          return "Not a valid folder name";
        }
        return fs.existsSync(path.join(parent.fsPath, trimmed))
          ? `${trimmed} already exists here`
          : undefined;
      },
    });
    const name = entered?.trim();
    if (!name) {
      return;
    }
    const target = await vscode.window.showQuickPick(TARGETS, {
      title: "Target",
      placeHolder: DEFAULT_TARGET,
      ignoreFocusOut: true,
    });
    if (!target) {
      return;
    }
    const root = vscode.Uri.joinPath(parent, name);
    await this.guard("New Project", async () => {
      const version = await this.pickKernel(target);
      if (!version) {
        return;
      }
      this.output.start(root, `Creating ${root.fsPath}`);
      const args = ["conductor", "new-project", root.fsPath, target, version, "--build-cache"];
      if (!(await this.task(`Creating ${name}`, args, { build: true }))) {
        return;
      }
      const open = "Open";
      const add = "Add to Workspace";
      const choice = await vscode.window.showInformationMessage(`Created ${name}`, open, add);
      if (choice === open) {
        await vscode.commands.executeCommand("vscode.openFolder", root);
      } else if (choice === add) {
        const end = vscode.workspace.workspaceFolders?.length ?? 0;
        vscode.workspace.updateWorkspaceFolders(end, 0, { uri: root });
      }
    });
  }

  private fetchTemplates(target: string, name?: string) {
    return vscode.window.withProgress(
      { location: vscode.ProgressLocation.Notification, title: "Fetching templates" },
      () =>
        queryTemplates(this.cli, target, name ? { name } : {}).catch((error: unknown) => {
          this.log.warn(`Could not list templates: ${String(error)}`);
          return [];
        }),
    );
  }

  private async pickKernel(target: string): Promise<string | undefined> {
    const rows = await this.fetchTemplates(target, KERNEL);
    const versions = [
      ...new Set(
        rows
          .filter((row) => row.name === KERNEL && isBromine(rowTemplate(row)))
          .map((row) => row.version),
      ),
    ];
    const [newest] = versions;
    const picked = await vscode.window.showQuickPick(
      [
        { label: LATEST, description: newest ?? "", version: newest ?? LATEST },
        ...versions.map((version) => ({ label: version, description: "", version })),
      ],
      { title: "Bromine kernel version", placeHolder: LATEST, ignoreFocusOut: true },
    );
    return picked?.version;
  }

  private async install(project: Project, chosen: TemplateRef | undefined): Promise<void> {
    const template = chosen ?? (await this.pickTemplate(project));
    if (!template) {
      return;
    }
    const spec = templateSpec(template);
    const args = [
      "conductor",
      "apply",
      "--project",
      project.root.fsPath,
      ...templateArgs(template),
    ];
    if (await this.task(`Installing ${spec}`, args, { project })) {
      await this.projects.refresh();
      done(`Installed ${spec} in ${project.name}`);
    }
  }

  private async pickTemplate(project: Project): Promise<TemplateRef | undefined> {
    const rows = await this.fetchTemplates(project.target);
    if (rows.length === 0) {
      void vscode.window.showInformationMessage(`No ${project.target} templates found`);
      return undefined;
    }
    const picked = await vscode.window.showQuickPick(
      rows.map((row) => {
        const installed = project.templates.find((t) => t.name === row.name);
        const detail = [
          row.location,
          row.local ? "cached" : "",
          installed ? `${installed.version} installed` : "",
        ];
        return {
          label: row.name,
          description: row.version,
          detail: detail.filter(Boolean).join(", "),
          template: { name: row.name, version: row.version, origin: row.location },
        };
      }),
      { title: `Install Template in ${project.name}`, matchOnDetail: true },
    );
    return picked?.template;
  }

  private async uninstall(project: Project, chosen: TemplateRef | undefined): Promise<void> {
    let template = chosen;
    if (!template) {
      const picked = await vscode.window.showQuickPick(
        project.templates.map((t) => ({ label: t.name, description: t.version, template: t })),
        { title: `Uninstall Template from ${project.name}` },
      );
      template = picked?.template;
    }
    if (!template) {
      return;
    }
    const confirm = "Uninstall";
    const choice = await vscode.window.showWarningMessage(
      `Uninstall ${template.name} from ${project.name}?`,
      {
        modal: true,
        ...(template.name === KERNEL
          ? { detail: "The project won't build without a kernel." }
          : {}),
      },
      confirm,
    );
    if (choice !== confirm) {
      return;
    }
    const args = ["conductor", "uninstall", "--project", project.root.fsPath, template.name];
    if (await this.task(`Uninstalling ${template.name}`, args, { project })) {
      await this.projects.refresh();
      done(`Uninstalled ${template.name} from ${project.name}`);
    }
  }

  private async switchKernel(project: Project): Promise<void> {
    const targets = project.templates.filter(switchable);
    if (!targets.some((template) => template.name === KERNEL)) {
      void vscode.window.showInformationMessage(`${project.name} already uses the Bromine kernel.`);
      return;
    }
    const names = targets.map((template) => template.name).join(" and ");
    const confirm = "Switch";
    const choice = await vscode.window.showWarningMessage(
      `Switch ${project.name} to the Bromine kernel?`,
      {
        modal: true,
        detail: `Bromine replaces the ${names} files in firmware/ and include/pros/. Your code in src/ does not change. To go back, install the PROS kernel from the Templates view.`,
      },
      confirm,
    );
    if (choice !== confirm) {
      return;
    }
    const rows = await this.fetchTemplates(project.target);
    const replacements = targets.flatMap((template) => {
      const found = newestBromine(rows, template.name);
      return found ? [found] : [];
    });
    if (!replacements.some((template) => template.name === KERNEL)) {
      void vscode.window.showErrorMessage(
        "Couldn't find the Bromine kernel in any depot or in the downloaded templates. Check the internet connection and refresh the Templates view.",
      );
      return;
    }
    for (const template of replacements) {
      const args = [
        "conductor",
        "apply",
        "--project",
        project.root.fsPath,
        "--force-apply",
        ...templateArgs({
          name: template.name,
          version: template.version,
          ...(template.origin ? { origin: template.origin } : {}),
        }),
      ];
      if (!(await this.task(`Switching ${template.name}`, args, { project }))) {
        await this.projects.refresh();
        return;
      }
    }
    await this.projects.refresh();
    const upload = "Build & Upload";
    void vscode.window
      .showInformationMessage(
        `${project.name} now uses the Bromine kernel. Build and upload it to see the change on the brain.`,
        upload,
      )
      .then((picked) => {
        if (picked === upload) {
          void vscode.commands.executeCommand("bromine.buildUpload");
        }
      });
  }
}
