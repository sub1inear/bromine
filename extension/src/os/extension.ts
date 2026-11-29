/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import * as vscode from "vscode";
import { Activity } from "../shared/activity";
import { Bootstrap } from "./bootstrap";
import { BrainInfo } from "./brain";
import { BuildOutput } from "./build";
import { Cli } from "../shared/cli";
import { Commands } from "./commands";
import { CrashLog } from "./crashes";
import { Dashboard } from "./dashboard";
import { Devices } from "./device";
import { IntelliSense } from "./intellisense";
import { PROJECT_FILE, Projects } from "./project";
import { ProjectEditor } from "./projectEditor";
import { Symbolizer } from "./symbolize";
import { Tasks } from "./tasks";
import { Catalog } from "./templates";
import { BrainTerminal } from "./terminal";
import { createViews } from "./views";

const OUTPUT_NAME = "Bromine OS";
const WALKTHROUGH = "sublinear.bromine#bromine.start";
const DOCS_URL = "https://sub1inear.github.io/bromine-os/docs/";

export interface OsServices {
  readonly cli: Cli;
  readonly cliReady: () => Promise<void>;
  readonly log: vscode.LogOutputChannel;
  readonly projects: Projects;
  readonly devices: Devices;
  readonly started: Promise<void>;
}

export function activate(context: vscode.ExtensionContext): OsServices {
  const log = vscode.window.createOutputChannel(OUTPUT_NAME, { log: true });
  const cli = new Cli(log);
  const activity = new Activity();
  const bootstrap = new Bootstrap(context.globalStorageUri, cli, activity, log);
  void bootstrap.start();
  const projects = new Projects(context.workspaceState, activity, log);
  const devices = new Devices(cli, () => bootstrap.cliReady());
  const output = new BuildOutput();
  const brain = new BrainInfo(cli, devices);
  const crashes = new CrashLog(context.workspaceState, projects);
  const terminal = new BrainTerminal(cli, bootstrap, projects, devices, crashes, activity);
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
      clearTerminal: () => {
        terminal.clear();
      },
    },
    activity,
    log,
  );
  const intelliSense = new IntelliSense(projects, (project) => commands.buildProject(project), log);
  context.subscriptions.push(
    activity,
    log,
    projects,
    devices,
    output,
    brain,
    crashes,
    commands,
    intelliSense,
    terminal,
    new Symbolizer(cli, bootstrap, projects, activity, log),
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
    new Dashboard(context.extensionUri, projects, devices, brain, crashes, commands),
    new Catalog(context.extensionUri, cli, bootstrap, projects),
    new ProjectEditor(context.extensionUri, projects),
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

  const started = refresh().then(() => {
    intelliSense.start();
  });
  return { cli, cliReady: () => bootstrap.cliReady(), log, projects, devices, started };
}
