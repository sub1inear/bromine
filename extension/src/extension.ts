/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import * as vscode from "vscode";
import { Bootstrap } from "./bootstrap";
import { BuildOutput } from "./build";
import { Cli } from "./cli";
import { Commands } from "./commands";
import { IntelliSense } from "./intellisense";
import { PROJECT_FILE, Projects } from "./project";
import { createTemplatesView } from "./templates";
import { BrainTerminal } from "./terminal";
import { createViews } from "./views";

const OUTPUT_NAME = "Bromine";
const WALKTHROUGH = "sublinear.bromine#bromine.start";

export async function activate(context: vscode.ExtensionContext): Promise<void> {
  const log = vscode.window.createOutputChannel(OUTPUT_NAME, { log: true });
  const cli = new Cli(log);
  const bootstrap = new Bootstrap(context.globalStorageUri, cli, log);
  const projects = new Projects(context.workspaceState, log);
  const output = new BuildOutput();
  const commands = new Commands(cli, bootstrap, projects, output, log);
  const terminal = new BrainTerminal(cli, bootstrap, projects);
  const intelliSense = new IntelliSense(projects, (project) => commands.buildProject(project), log);
  context.subscriptions.push(
    log,
    projects,
    output,
    intelliSense,
    terminal,
    ...terminal.register(),
    vscode.commands.registerCommand("bromine.showOutput", () => {
      log.show();
    }),
    vscode.commands.registerCommand("bromine.setup", () => bootstrap.start()),
    vscode.commands.registerCommand("bromine.welcome", () =>
      vscode.commands.executeCommand("workbench.action.openWalkthrough", WALKTHROUGH, false),
    ),
    ...commands.register(),
    ...createViews(projects),
    ...createTemplatesView(cli, bootstrap, projects),
  );

  const refresh = (): Promise<void> => projects.refresh();
  const watcher = vscode.workspace.createFileSystemWatcher(`**/${PROJECT_FILE}`);
  context.subscriptions.push(
    watcher,
    watcher.onDidCreate(refresh),
    watcher.onDidChange(refresh),
    watcher.onDidDelete(refresh),
    vscode.workspace.onDidChangeWorkspaceFolders(refresh),
  );

  await refresh();
  intelliSense.start();
  void bootstrap.start();
}

export function deactivate(): void {}
