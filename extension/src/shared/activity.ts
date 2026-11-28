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
const PERCENT = 100;

export type Report = (message: string, fraction?: number) => void;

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
  private progress: vscode.Progress<{ message?: string; increment?: number }> | undefined;
  private replace: (() => void) | undefined;
  private message: string | undefined;
  private fraction: number | undefined;
  private shown = 0;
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
      task = work((message, fraction) => {
        this.report(`${label}: ${message}`, fraction);
      }, source.token);
    } else {
      void vscode.commands.executeCommand("setContext", BUSY_CONTEXT, true);
      this.message = undefined;
      this.fraction = undefined;
      task = work((message, fraction) => {
        this.report(message, fraction);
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
        this.replace = undefined;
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
      if (!done) {
        this.show(running, settled);
      }
    }, PROGRESS_DELAY);
  }

  private show(running: Running, settled: Promise<undefined>): void {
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
        return new Promise<undefined>((resolve) => {
          void settled.then(resolve);
          this.replace = () => {
            this.progress = undefined;
            resolve(undefined);
            this.show(running, settled);
          };
          this.progress = progress;
          this.shown = 0;
          if (this.message !== undefined) {
            this.report(this.message, this.fraction);
          }
        });
      },
    );
  }

  private report(message: string, fraction?: number): void {
    this.message = message;
    this.fraction = fraction;
    if (!this.progress) {
      return;
    }
    if (fraction === undefined) {
      this.progress.report({ message });
      return;
    }
    const percent = Math.min(PERCENT, Math.max(0, fraction * PERCENT));
    if (percent < this.shown) {
      this.replace?.();
      return;
    }
    this.progress.report({ message, increment: percent - this.shown });
    this.shown = percent;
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
