/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import * as vscode from "vscode";
import { Bootstrap } from "./bootstrap";
import { BrainView } from "./brain";
import { BuildOutput } from "./build";
import { Cli } from "./cli";
import { Commands } from "./commands";
import { Devices } from "./device";
import { IntelliSense } from "./intellisense";
import { PROJECT_FILE, Projects } from "./project";
import { Symbolizer } from "./symbolize";
import { Tasks } from "./tasks";
import { createTemplatesView } from "./templates";
import { BrainTerminal } from "./terminal";
import { createViews } from "./views";

const OUTPUT_NAME = "Bromine";
const WALKTHROUGH = "sublinear.bromine#bromine.start";
const DOCS_URL = "https://sub1inear.github.io/bromine-os/docs/";

export async function activate(context: vscode.ExtensionContext): Promise<void> {
  const log = vscode.window.createOutputChannel(OUTPUT_NAME, { log: true });
  const cli = new Cli(log);
  const bootstrap = new Bootstrap(context.globalStorageUri, cli, log);
  void bootstrap.start();
  const projects = new Projects(context.workspaceState, log);
  const devices = new Devices(cli, () => bootstrap.cliReady());
  const output = new BuildOutput();
  const brain = new BrainView(cli, devices);
  const terminal = new BrainTerminal(cli, bootstrap, projects, devices);
  const commands = new Commands(
    cli,
    bootstrap,
    projects,
    output,
    devices,
    {
      deviceChanged: (port) => {
        brain.refresh(port);
      },
      openTerminal: () => terminal.open(),
    },
    log,
  );
  const intelliSense = new IntelliSense(projects, (project) => commands.buildProject(project), log);
  context.subscriptions.push(
    log,
    projects,
    devices,
    output,
    brain,
    intelliSense,
    terminal,
    new Symbolizer(cli, bootstrap, projects, log),
    new Tasks(cli, bootstrap, projects),
    ...terminal.register(),
    vscode.commands.registerCommand("bromine.showOutput", () => {
      log.show();
    }),
    vscode.commands.registerCommand("bromine.setup", () => bootstrap.start()),
    vscode.commands.registerCommand("bromine.welcome", () =>
      vscode.commands.executeCommand("workbench.action.openWalkthrough", WALKTHROUGH, false),
    ),
    vscode.commands.registerCommand("bromine.openDocs", () =>
      vscode.env.openExternal(vscode.Uri.parse(DOCS_URL)),
    ),
    ...commands.register(),
    ...createViews(projects, devices),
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
}

export function deactivate(): void {}
