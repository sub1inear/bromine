/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import * as path from "node:path";
import * as vscode from "vscode";
import type { Bootstrap } from "./bootstrap";
import type { Cli } from "../shared/cli";
import type { Project, Projects } from "./project";

const TASK_TYPE = "bromine";
const PROBLEM_MATCHER = "$bromine-gcc";

type TaskCommand = "build" | "clean" | "upload" | "buildUpload" | "buildUploadTerminal";

interface Definition extends vscode.TaskDefinition {
  readonly command: TaskCommand;
  readonly project?: string;
}

interface Spec {
  readonly name: string;
  readonly args: readonly string[];
  readonly group?: vscode.TaskGroup;
  readonly matcher: boolean;
}

const SPECS: Readonly<Record<TaskCommand, Spec>> = {
  build: { name: "Build", args: ["make"], group: vscode.TaskGroup.Build, matcher: true },
  clean: { name: "Clean", args: ["make", "clean"], group: vscode.TaskGroup.Clean, matcher: false },
  upload: { name: "Upload", args: ["upload"], matcher: false },
  buildUpload: { name: "Build & Upload", args: ["make-upload"], matcher: true },
  buildUploadTerminal: {
    name: "Build, Upload & Terminal",
    args: ["make-upload-terminal"],
    matcher: true,
  },
};

function isDefinition(value: vscode.TaskDefinition): value is Definition {
  return typeof value.command === "string" && value.command in SPECS;
}

export class Tasks implements vscode.TaskProvider, vscode.Disposable {
  private readonly registration: vscode.Disposable;

  constructor(
    private readonly cli: Cli,
    private readonly bootstrap: Bootstrap,
    private readonly projects: Projects,
  ) {
    this.registration = vscode.tasks.registerTaskProvider(TASK_TYPE, this);
  }

  async provideTasks(): Promise<vscode.Task[]> {
    await this.bootstrap.cliReady();
    return this.projects.list.flatMap((project) =>
      (Object.keys(SPECS) as TaskCommand[]).map((command) =>
        this.create({ type: TASK_TYPE, command, project: this.relative(project) }, project),
      ),
    );
  }

  async resolveTask(task: vscode.Task): Promise<vscode.Task | undefined> {
    const definition = task.definition;
    if (!isDefinition(definition)) {
      return undefined;
    }
    await this.bootstrap.cliReady();
    const project = this.find(definition.project);
    return project ? this.create(definition, project, task.scope) : undefined;
  }

  dispose(): void {
    this.registration.dispose();
  }

  private relative(project: Project): string {
    const folder = vscode.workspace.getWorkspaceFolder(project.root);
    return folder
      ? path.relative(folder.uri.fsPath, project.root.fsPath) || "."
      : project.root.fsPath;
  }

  private find(location: string | undefined): Project | undefined {
    if (!location) {
      return this.projects.active;
    }
    return this.projects.list.find(
      (project) => this.relative(project) === location || project.root.fsPath === location,
    );
  }

  private create(
    definition: Definition,
    project: Project,
    scope?: vscode.WorkspaceFolder | vscode.TaskScope,
  ): vscode.Task {
    const spec = SPECS[definition.command];
    const [command = "", ...rest] = spec.args;
    const root = project.root.fsPath;
    const execution = new vscode.ProcessExecution(
      this.cli.executable(),
      [command, "--project", root, ...rest],
      { cwd: root },
    );
    const task = new vscode.Task(
      definition,
      scope ?? vscode.workspace.getWorkspaceFolder(project.root) ?? vscode.TaskScope.Workspace,
      this.projects.list.length > 1 ? `${spec.name} ${project.name}` : spec.name,
      TASK_TYPE,
      execution,
      spec.matcher ? [PROBLEM_MATCHER] : [],
    );
    if (spec.group) {
      task.group = spec.group;
    }
    task.presentationOptions = { reveal: vscode.TaskRevealKind.Always, clear: true };
    return task;
  }
}
