/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import { spawn } from "node:child_process";
import * as vscode from "vscode";

const EXECUTABLE = "bromine";
const JSON_FLAG = "--json";
const VERSION_FLAG = "--version";
const PATH_SETTING = "cli.path";
const SECTION = "bromine";
const LINE_BREAK = /\r?\n/;

export type Level = "debug" | "info" | "warning" | "error";

export type CliRecord =
  | { readonly type: "message"; readonly level: Level; readonly text: string }
  | { readonly type: "result"; readonly kind: string; readonly data: unknown }
  | {
      readonly type: "progress";
      readonly task: string;
      readonly done: number;
      readonly total: number | null;
    }
  | { readonly type: "output"; readonly stream: string; readonly text: string };

export interface RunOptions {
  readonly cwd?: string;
  readonly token?: vscode.CancellationToken;
  readonly onRecord?: (record: CliRecord) => void;
}

export interface RunOutcome {
  readonly code: number | null;
  readonly results: ReadonlyMap<string, unknown>;
  readonly errors: readonly string[];
}

export class CliError extends Error {
  constructor(
    message: string,
    readonly outcome?: RunOutcome,
  ) {
    super(message);
    this.name = "CliError";
  }
}

function parseRecord(line: string): CliRecord | undefined {
  let value: unknown;
  try {
    value = JSON.parse(line);
  } catch {
    return undefined;
  }
  if (typeof value !== "object" || value === null || !("type" in value)) {
    return undefined;
  }
  switch (value.type) {
    case "message":
    case "result":
    case "progress":
    case "output":
      return value as CliRecord;
    default:
      return undefined;
  }
}

class LineSplitter {
  private pending = "";

  constructor(private readonly onLine: (line: string) => void) {}

  push(chunk: string): void {
    const lines = (this.pending + chunk).split(LINE_BREAK);
    this.pending = lines.pop() ?? "";
    for (const line of lines) {
      this.onLine(line);
    }
  }

  flush(): void {
    if (this.pending) {
      this.onLine(this.pending);
      this.pending = "";
    }
  }
}

export class Cli {
  private managed: string | undefined;

  constructor(private readonly log: vscode.LogOutputChannel) {}

  configured(): string {
    return vscode.workspace.getConfiguration(SECTION).get<string>(PATH_SETTING, "").trim();
  }

  useManaged(executable: string): void {
    this.managed = executable;
  }

  executable(): string {
    return this.configured() || this.managed || EXECUTABLE;
  }

  async version(): Promise<string | undefined> {
    try {
      const text = await this.capture([VERSION_FLAG]);
      return text.trim().split(/\s+/).pop();
    } catch (error) {
      this.log.warn(`${this.executable()} ${VERSION_FLAG}: ${String(error)}`);
      return undefined;
    }
  }

  async run(args: readonly string[], options: RunOptions = {}): Promise<RunOutcome> {
    const executable = this.executable();
    const argv = [...args, JSON_FLAG];
    this.log.info(`${executable} ${argv.join(" ")}`);
    const results = new Map<string, unknown>();
    const errors: string[] = [];
    const child = spawn(executable, argv, {
      cwd: options.cwd,
      windowsHide: true,
      stdio: ["ignore", "pipe", "pipe"],
    });
    const cancel = options.token?.onCancellationRequested(() => child.kill());
    const stdout = new LineSplitter((line) => {
      const record = parseRecord(line);
      if (!record) {
        if (line.trim()) {
          this.log.info(line);
        }
        return;
      }
      if (record.type === "result") {
        results.set(record.kind, record.data);
      } else if (record.type === "message") {
        this.logMessage(record.level, record.text);
        if (record.level === "error") {
          errors.push(record.text);
        }
      }
      options.onRecord?.(record);
    });
    const stderr = new LineSplitter((line) => {
      if (line.trim()) {
        this.log.warn(line);
      }
    });
    child.stdout.setEncoding("utf8").on("data", (chunk: string) => {
      stdout.push(chunk);
    });
    child.stderr.setEncoding("utf8").on("data", (chunk: string) => {
      stderr.push(chunk);
    });
    try {
      const code = await new Promise<number | null>((resolve, reject) => {
        child.on("error", reject);
        child.on("close", resolve);
      });
      stdout.flush();
      stderr.flush();
      return { code, results, errors };
    } catch (error) {
      throw new CliError(`Could not run ${executable}: ${String(error)}`);
    } finally {
      cancel?.dispose();
    }
  }

  async runChecked(args: readonly string[], options: RunOptions = {}): Promise<RunOutcome> {
    const outcome = await this.run(args, options);
    if (outcome.code !== 0) {
      const detail = outcome.errors.at(-1) ?? `exited with code ${String(outcome.code)}`;
      throw new CliError(detail, outcome);
    }
    return outcome;
  }

  private capture(args: readonly string[]): Promise<string> {
    const executable = this.executable();
    return new Promise((resolve, reject) => {
      const child = spawn(executable, args, {
        windowsHide: true,
        stdio: ["ignore", "pipe", "ignore"],
      });
      let text = "";
      child.stdout.setEncoding("utf8").on("data", (chunk: string) => {
        text += chunk;
      });
      child.on("error", reject);
      child.on("close", (code) => {
        if (code === 0) {
          resolve(text);
        } else {
          reject(new CliError(`exited with code ${String(code)}`));
        }
      });
    });
  }

  private logMessage(level: Level, text: string): void {
    switch (level) {
      case "debug":
        this.log.debug(text);
        break;
      case "info":
        this.log.info(text);
        break;
      case "warning":
        this.log.warn(text);
        break;
      case "error":
        this.log.error(text);
        break;
    }
  }
}
