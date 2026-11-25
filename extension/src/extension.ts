/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import * as vscode from "vscode";
import { Cli } from "./cli";
import { findProjects, PROJECT_FILE } from "./project";

const OUTPUT_NAME = "Bromine";
const HAS_PROJECT = "bromine.hasProject";

export async function activate(context: vscode.ExtensionContext): Promise<void> {
  const log = vscode.window.createOutputChannel(OUTPUT_NAME, { log: true });
  const cli = new Cli(log);
  context.subscriptions.push(
    log,
    vscode.commands.registerCommand("bromine.showOutput", () => {
      log.show();
    }),
  );

  const refresh = async (): Promise<void> => {
    const projects = await findProjects();
    await vscode.commands.executeCommand("setContext", HAS_PROJECT, projects.length > 0);
    for (const project of projects) {
      log.info(`Project: ${project.name} (${project.target}) at ${project.root.fsPath}`);
    }
  };
  const watcher = vscode.workspace.createFileSystemWatcher(`**/${PROJECT_FILE}`);
  context.subscriptions.push(
    watcher,
    watcher.onDidCreate(refresh),
    watcher.onDidChange(refresh),
    watcher.onDidDelete(refresh),
    vscode.workspace.onDidChangeWorkspaceFolders(refresh),
  );

  await refresh();
  void cli.version().then((version) => {
    if (version) {
      log.info(`CLI: ${cli.executable()} ${version}`);
    }
  });
}

export function deactivate(): void {}
