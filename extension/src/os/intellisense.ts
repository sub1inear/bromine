/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import * as path from "node:path";
import * as vscode from "vscode";
import type { Project, Projects } from "./project";

export const DATABASE_FILE = "compile_commands.json";
const CPPTOOLS = "ms-vscode.cpptools";
const CLANGD = "llvm-vs-code-extensions.vscode-clangd";
const CPPTOOLS_SECTION = "C_Cpp";
const COMPILE_COMMANDS = "default.compileCommands";
const ENGINE = "intelliSenseEngine";
const ENGINE_DISABLED = "disabled";
const CONFIGURE_SETTING = "bromine.configureIntelliSense";
const WORKSPACE_FOLDER = "${workspaceFolder}";
const SOURCE_DIRECTORY = "src";
const C_COMPILER = "clang";
const CXX_COMPILER = "clang++";
const C_EXTENSIONS = [".c"];
const CXX_EXTENSIONS = [".cc", ".cpp", ".cxx", ".c++"];
const LANGUAGES = ["c", "cpp"];
const INDENT = 4;
const BUILD = "Build";

interface Entry {
  readonly arguments: readonly string[];
  readonly directory: string;
  readonly file: string;
}

function isEntry(value: unknown): value is Entry {
  if (typeof value !== "object" || value === null) {
    return false;
  }
  const entry = value as Record<string, unknown>;
  return (
    Array.isArray(entry.arguments) &&
    entry.arguments.every((arg) => typeof arg === "string") &&
    typeof entry.directory === "string" &&
    typeof entry.file === "string"
  );
}

function database(project: Project): vscode.Uri {
  return vscode.Uri.joinPath(project.root, DATABASE_FILE);
}

async function exists(uri: vscode.Uri): Promise<boolean> {
  try {
    await vscode.workspace.fs.stat(uri);
    return true;
  } catch {
    return false;
  }
}

function contains(root: vscode.Uri, uri: vscode.Uri): boolean {
  const relative = path.relative(root.fsPath, uri.fsPath);
  return relative !== "" && !relative.startsWith("..") && !path.isAbsolute(relative);
}

function compilerFor(file: string): string | undefined {
  const extension = path.extname(file).toLowerCase();
  if (C_EXTENSIONS.includes(extension)) {
    return C_COMPILER;
  }
  return CXX_EXTENSIONS.includes(extension) ? CXX_COMPILER : undefined;
}

function samePath(a: string, b: string): boolean {
  const normal = (file: string): string => {
    const resolved = path.resolve(file);
    return process.platform === "win32" ? resolved.toLowerCase() : resolved;
  };
  return normal(a) === normal(b);
}

function compileCommandsSetting(folder: vscode.WorkspaceFolder, project: Project): string {
  const relative = path.relative(folder.uri.fsPath, database(project).fsPath);
  return [WORKSPACE_FOLDER, ...relative.split(path.sep)].join("/");
}

export class IntelliSense implements vscode.Disposable {
  private readonly disposables: vscode.Disposable[] = [];
  private readonly prompted = new Set<string>();

  constructor(
    private readonly projects: Projects,
    private readonly build: (project: Project) => Promise<void>,
    private readonly log: vscode.LogOutputChannel,
  ) {
    const watcher = vscode.workspace.createFileSystemWatcher(`**/${DATABASE_FILE}`, false, true);
    const configure = (): Promise<void> => this.configure();
    this.disposables.push(
      watcher,
      watcher.onDidCreate(configure),
      watcher.onDidDelete((uri) => this.deleted(uri)),
      projects.onDidChange(configure),
      vscode.extensions.onDidChange(configure),
      vscode.workspace.onDidChangeConfiguration((event) => {
        if (
          event.affectsConfiguration(CONFIGURE_SETTING) ||
          event.affectsConfiguration(`${CPPTOOLS_SECTION}.${ENGINE}`)
        ) {
          void this.configure();
        }
      }),
      vscode.workspace.onDidOpenTextDocument((document) => this.check(document)),
      vscode.workspace.onDidCreateFiles((event) => this.add(event.files)),
      vscode.workspace.onDidRenameFiles((event) =>
        this.add(event.files.map((file) => file.newUri)),
      ),
    );
  }

  start(): void {
    void this.configure();
    for (const document of vscode.workspace.textDocuments) {
      void this.check(document);
    }
  }

  dispose(): void {
    for (const disposable of this.disposables) {
      disposable.dispose();
    }
  }

  private enabled(): boolean {
    return vscode.workspace.getConfiguration().get<boolean>(CONFIGURE_SETTING, true);
  }

  private projectFor(uri: vscode.Uri): Project | undefined {
    return this.projects.list
      .filter((project) => contains(project.root, uri))
      .sort((a, b) => b.root.fsPath.length - a.root.fsPath.length)[0];
  }

  private async configure(): Promise<void> {
    if (!this.enabled() || !vscode.extensions.getExtension(CPPTOOLS)) {
      return;
    }
    for (const folder of vscode.workspace.workspaceFolders ?? []) {
      const settings = vscode.workspace.getConfiguration(CPPTOOLS_SECTION, folder.uri);
      if (settings.get<string>(ENGINE) === ENGINE_DISABLED) {
        continue;
      }
      const inFolder = this.projects.list.filter(
        (project) =>
          project.root.fsPath === folder.uri.fsPath || contains(folder.uri, project.root),
      );
      const active = this.projects.active;
      const ordered = active && inFolder.includes(active) ? [active, ...inFolder] : inFolder;
      let chosen: Project | undefined;
      for (const project of ordered) {
        if (await exists(database(project))) {
          chosen = project;
          break;
        }
      }
      if (!chosen) {
        continue;
      }
      const wanted = compileCommandsSetting(folder, chosen);
      const current = settings.inspect<unknown>(COMPILE_COMMANDS)?.workspaceFolderValue;
      const ours = inFolder.map((project) => compileCommandsSetting(folder, project));
      const userValue =
        current !== undefined && (typeof current !== "string" || !ours.includes(current));
      if (current === wanted || userValue) {
        continue;
      }
      await settings.update(COMPILE_COMMANDS, wanted, vscode.ConfigurationTarget.WorkspaceFolder);
      this.log.info(`C/C++ compile commands for ${folder.name}: ${wanted}`);
    }
  }

  private async check(document: vscode.TextDocument): Promise<void> {
    if (
      !this.enabled() ||
      document.uri.scheme !== "file" ||
      !LANGUAGES.includes(document.languageId) ||
      ![CPPTOOLS, CLANGD].some((id) => vscode.extensions.getExtension(id))
    ) {
      return;
    }
    const project = this.projectFor(document.uri);
    if (!project || this.prompted.has(project.root.fsPath)) {
      return;
    }
    this.prompted.add(project.root.fsPath);
    if (await exists(database(project))) {
      return;
    }
    await this.offerBuild(project);
  }

  private async deleted(uri: vscode.Uri): Promise<void> {
    await this.configure();
    const project = this.projects.list.find((candidate) =>
      samePath(database(candidate).fsPath, uri.fsPath),
    );
    if (this.enabled() && project) {
      this.prompted.add(project.root.fsPath);
      await this.offerBuild(project);
    }
  }

  private async offerBuild(project: Project): Promise<void> {
    const choice = await vscode.window.showInformationMessage(
      `Build ${project.name} to set up code completion.`,
      BUILD,
    );
    if (choice === BUILD) {
      await this.build(project);
    }
  }

  private async add(files: readonly vscode.Uri[]): Promise<void> {
    const byProject = new Map<Project, vscode.Uri[]>();
    for (const file of files) {
      const project = this.projectFor(file);
      if (
        project &&
        compilerFor(file.fsPath) &&
        contains(vscode.Uri.joinPath(project.root, SOURCE_DIRECTORY), file)
      ) {
        byProject.set(project, [...(byProject.get(project) ?? []), file]);
      }
    }
    for (const [project, sources] of byProject) {
      try {
        await this.extend(project, sources);
      } catch (error) {
        this.log.warn(`Could not update ${database(project).fsPath}: ${String(error)}`);
      }
    }
  }

  private async extend(project: Project, sources: readonly vscode.Uri[]): Promise<void> {
    const uri = database(project);
    if (!(await exists(uri))) {
      return;
    }
    const parsed: unknown = JSON.parse(
      new TextDecoder().decode(await vscode.workspace.fs.readFile(uri)),
    );
    if (!Array.isArray(parsed)) {
      return;
    }
    const entries: unknown[] = parsed;
    const known = entries.filter(isEntry);
    let changed = false;
    for (const source of sources) {
      const compiler = compilerFor(source.fsPath);
      const model = known.find((entry) => entry.arguments[0] === compiler);
      if (
        !model ||
        known.some((entry) => samePath(path.resolve(entry.directory, entry.file), source.fsPath))
      ) {
        continue;
      }
      const entry: Entry = {
        arguments: [...model.arguments.slice(0, -1), source.fsPath],
        directory: model.directory,
        file: source.fsPath,
      };
      entries.push(entry);
      known.push(entry);
      changed = true;
    }
    if (changed) {
      await vscode.workspace.fs.writeFile(
        uri,
        new TextEncoder().encode(JSON.stringify(entries, undefined, INDENT)),
      );
      this.log.info(`Added new sources to ${uri.fsPath}`);
    }
  }
}
