/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import * as vscode from "vscode";
import type { Projects } from "./project";
import type { CrashView } from "./protocol";

const STORAGE_KEY = "bromine.crashes";
const LIMIT = 20;
const IDLE = 1000;
const LINE_LIMIT = 200;
const HEX = 16;
const IMAGE_START = 0x03800000;
const IMAGE_END = 0x08000000;
const ADDRESS = /\b0x[0-9a-fA-F]{8}\b/g;
const LINE_BREAK = /\r?\n/;
const FATAL = /^Fatal error: (.+)$/;
const EXCEPTION = /^((?:DATA|PREFETCH) ABORT|UNDEFINED INSTRUCTION) EXCEPTION/;
const TASK = /^(?:Task|CURRENT TASK): (.+)$/;

interface Pending {
  readonly title: string;
  task?: string;
  readonly addresses: string[];
  lines: number;
}

function sentence(text: string): string {
  const lower = text.toLowerCase();
  return lower.charAt(0).toUpperCase() + lower.slice(1);
}

function title(line: string): string | undefined {
  const fatal = FATAL.exec(line);
  if (fatal?.[1]) {
    const detail = fatal[1].trim();
    return detail.charAt(0).toUpperCase() + detail.slice(1);
  }
  const exception = EXCEPTION.exec(line);
  return exception?.[1] ? sentence(exception[1]) : undefined;
}

export class CrashLog implements vscode.Disposable {
  private crashes: CrashView[];
  private pending: Pending | undefined;
  private partial = "";
  private timer: ReturnType<typeof setTimeout> | undefined;
  private readonly changed = new vscode.EventEmitter<void>();
  readonly onDidChange = this.changed.event;

  constructor(
    private readonly state: vscode.Memento,
    private readonly projects: Projects,
  ) {
    this.crashes = state.get<CrashView[]>(STORAGE_KEY, []);
  }

  get list(): readonly CrashView[] {
    return this.crashes;
  }

  feed(text: string): void {
    const lines = (this.partial + text).split(LINE_BREAK);
    this.partial = lines.pop() ?? "";
    for (const line of lines) {
      this.line(line.trim());
    }
    if (this.pending) {
      clearTimeout(this.timer);
      this.timer = setTimeout(() => {
        this.finish();
      }, IDLE);
    }
  }

  async clear(): Promise<void> {
    this.crashes = [];
    await this.state.update(STORAGE_KEY, this.crashes);
    this.changed.fire();
  }

  dispose(): void {
    clearTimeout(this.timer);
    this.changed.dispose();
  }

  private line(line: string): void {
    const heading = title(line);
    if (heading) {
      this.finish();
      this.pending = { title: heading, addresses: [], lines: 0 };
      return;
    }
    const pending = this.pending;
    if (!pending) {
      return;
    }
    pending.lines += 1;
    const task = TASK.exec(line);
    if (task?.[1] && !pending.task) {
      pending.task = task[1].trim();
    }
    for (const [match] of line.matchAll(ADDRESS)) {
      const address = Number.parseInt(match, HEX);
      const text = match.toLowerCase();
      if (address >= IMAGE_START && address < IMAGE_END && !pending.addresses.includes(text)) {
        pending.addresses.push(text);
      }
    }
    if (pending.lines >= LINE_LIMIT) {
      this.finish();
    }
  }

  private finish(): void {
    clearTimeout(this.timer);
    const pending = this.pending;
    this.pending = undefined;
    if (!pending) {
      return;
    }
    const time = Date.now();
    const project = this.projects.active?.name;
    const crash: CrashView = {
      id: `${String(time)}-${String(this.crashes.length)}`,
      time,
      title: pending.title,
      addresses: pending.addresses,
      ...(pending.task ? { task: pending.task } : {}),
      ...(project ? { project } : {}),
    };
    this.crashes = [crash, ...this.crashes].slice(0, LIMIT);
    void this.state.update(STORAGE_KEY, this.crashes);
    this.changed.fire();
  }
}
