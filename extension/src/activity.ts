/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import * as vscode from "vscode";

const CANCEL_COMMAND = "bromine.cancel";
const BUSY_CONTEXT = "bromine.busy";
const PROGRESS_DELAY = 500;
const STATUS_TIMEOUT = 5000;

export type Report = (message: string) => void;

export interface Action {
  readonly label: string;
  readonly run: () => unknown;
}

interface Running {
  readonly label: string;
  readonly source: vscode.CancellationTokenSource;
  readonly outer: Running | undefined;
}

export class Activity implements vscode.Disposable {
  private running: Running | undefined;
  private progress: vscode.Progress<{ message?: string }> | undefined;
  private message: string | undefined;
  private status: vscode.Disposable | undefined;
  private readonly failures = new Set<string>();
  private readonly disposables: vscode.Disposable[];

  constructor() {
    this.disposables = [
      vscode.commands.registerCommand(CANCEL_COMMAND, () => {
        this.cancel();
      }),
    ];
  }

  async run<T>(
    label: string,
    work: (report: Report, token: vscode.CancellationToken) => Promise<T>,
  ): Promise<T> {
    const source = new vscode.CancellationTokenSource();
    const outer = this.running;
    const running: Running = { label, source, outer };
    this.running = running;
    this.clearStatus();
    let task: Promise<T>;
    if (outer) {
      this.report(label);
      task = work((message) => {
        this.report(`${label}: ${message}`);
      }, source.token);
    } else {
      void vscode.commands.executeCommand("setContext", BUSY_CONTEXT, true);
      this.message = undefined;
      task = work((message) => {
        this.report(message);
      }, source.token);
      this.notify(running, task);
    }
    try {
      return await task;
    } finally {
      source.dispose();
      this.running = outer;
      if (outer) {
        this.report(outer.label);
      } else {
        this.progress = undefined;
        void vscode.commands.executeCommand("setContext", BUSY_CONTEXT, false);
      }
    }
  }

  succeed(message: string): void {
    this.showStatus(`$(check) ${message}`);
  }

  note(message: string): void {
    this.showStatus(`$(error) ${message}`);
  }

  inform(message: string): void {
    void vscode.window.showInformationMessage(message);
  }

  async fail(message: string, action?: Action): Promise<void> {
    if (this.failures.has(message)) {
      return;
    }
    this.failures.add(message);
    try {
      const choice = await vscode.window.showErrorMessage(
        message,
        ...(action ? [action.label] : []),
      );
      if (action && choice === action.label) {
        void action.run();
      }
    } finally {
      this.failures.delete(message);
    }
  }

  cancel(): void {
    this.running?.source.cancel();
  }

  dispose(): void {
    this.running?.source.cancel();
    this.clearStatus();
    for (const disposable of this.disposables) {
      disposable.dispose();
    }
  }

  private notify(running: Running, task: Promise<unknown>): void {
    const settled = task.then(
      () => undefined,
      () => undefined,
    );
    let done = false;
    void settled.then(() => {
      done = true;
    });
    setTimeout(() => {
      if (done) {
        return;
      }
      void vscode.window.withProgress(
        {
          location: vscode.ProgressLocation.Notification,
          title: running.label,
          cancellable: true,
        },
        (progress, token) => {
          token.onCancellationRequested(() => {
            running.source.cancel();
          });
          this.progress = progress;
          if (this.message !== undefined) {
            progress.report({ message: this.message });
          }
          return settled;
        },
      );
    }, PROGRESS_DELAY);
  }

  private report(message: string): void {
    this.message = message;
    this.progress?.report({ message });
  }

  private showStatus(text: string): void {
    this.clearStatus();
    this.status = vscode.window.setStatusBarMessage(text, STATUS_TIMEOUT);
  }

  private clearStatus(): void {
    this.status?.dispose();
    this.status = undefined;
  }
}
