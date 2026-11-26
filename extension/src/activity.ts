/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import * as vscode from "vscode";

const ITEM_ID = "bromine.activity";
const ITEM_COMMAND = "bromine.activity";
const CANCEL_COMMAND = "bromine.cancel";
const BUSY_CONTEXT = "bromine.busy";
const PRIORITY = 97;
const SUCCESS_TIMEOUT = 5000;
const ERROR_BACKGROUND = "statusBarItem.errorBackground";

export type Report = (message: string) => void;

type Action = () => unknown;

interface Running {
  readonly label: string;
  readonly source: vscode.CancellationTokenSource;
  readonly action?: Action;
}

interface Settled {
  readonly action?: Action;
}

export class Activity implements vscode.Disposable {
  private readonly item = vscode.window.createStatusBarItem(
    ITEM_ID,
    vscode.StatusBarAlignment.Left,
    PRIORITY,
  );
  private running: Running | undefined;
  private settled: Settled | undefined;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private readonly disposables: vscode.Disposable[];

  constructor() {
    this.item.name = "Bromine Activity";
    this.item.command = ITEM_COMMAND;
    this.disposables = [
      vscode.commands.registerCommand(ITEM_COMMAND, () => {
        this.click();
      }),
      vscode.commands.registerCommand(CANCEL_COMMAND, () => {
        this.cancel();
      }),
    ];
  }

  async run<T>(
    label: string,
    work: (report: Report, token: vscode.CancellationToken) => Promise<T>,
    action?: Action,
  ): Promise<T> {
    const source = new vscode.CancellationTokenSource();
    const outer = this.running;
    clearTimeout(this.timer);
    this.settled = undefined;
    this.running = { label, source, ...(action ? { action } : {}) };
    this.show(`$(sync~spin) ${label}`, `${label}. Click to see the output.`);
    void vscode.commands.executeCommand("setContext", BUSY_CONTEXT, true);
    try {
      return await work((message) => {
        this.show(`$(sync~spin) ${label}: ${message}`, `${label}: ${message}`);
      }, source.token);
    } finally {
      source.dispose();
      this.running = outer;
      if (outer) {
        this.show(`$(sync~spin) ${outer.label}`, outer.label);
      } else {
        void vscode.commands.executeCommand("setContext", BUSY_CONTEXT, false);
        this.hideIfIdle();
      }
    }
  }

  succeed(message: string): void {
    this.settle(`$(check) ${message}`, message);
    this.timer = setTimeout(() => {
      this.clear();
    }, SUCCESS_TIMEOUT);
  }

  inform(message: string, detail?: string, action?: Action): void {
    this.settle(`$(info) ${message}`, detail ?? message, action);
  }

  fail(message: string, detail?: string, action?: Action): void {
    this.settle(`$(error) ${message}`, detail ? `${message}: ${detail}` : message, action);
    this.item.backgroundColor = new vscode.ThemeColor(ERROR_BACKGROUND);
  }

  cancel(): void {
    this.running?.source.cancel();
  }

  dispose(): void {
    clearTimeout(this.timer);
    this.running?.source.cancel();
    this.item.dispose();
    for (const disposable of this.disposables) {
      disposable.dispose();
    }
  }

  private settle(text: string, tooltip: string, action?: Action): void {
    clearTimeout(this.timer);
    this.settled = action ? { action } : {};
    if (!this.running) {
      this.show(text, action ? `${tooltip}\n\nClick to see the output.` : tooltip);
    }
  }

  private show(text: string, tooltip: string): void {
    this.item.text = text;
    this.item.tooltip = tooltip;
    this.item.backgroundColor = undefined;
    this.item.show();
  }

  private click(): void {
    if (this.running) {
      void this.running.action?.();
      return;
    }
    const action = this.settled?.action;
    this.clear();
    void action?.();
  }

  private clear(): void {
    clearTimeout(this.timer);
    this.settled = undefined;
    this.hideIfIdle();
  }

  private hideIfIdle(): void {
    if (!this.running && !this.settled) {
      this.item.hide();
    }
  }
}
