/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import { type ChildProcess, spawn } from "node:child_process";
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
  readonly quiet?: boolean;
}

export interface RunOutcome {
  readonly code: number | null;
  readonly results: ReadonlyMap<string, unknown>;
  readonly errors: readonly string[];
}

export interface Session {
  readonly onRecord: vscode.Event<CliRecord>;
  readonly onLine: vscode.Event<string>;
  readonly exited: Promise<number | null>;
  write(text: string): void;
  close(): void;
  kill(): void;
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

export function progressFraction(record: CliRecord & { type: "progress" }): number | undefined {
  return record.total ? record.done / record.total : undefined;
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
    const results = new Map<string, unknown>();
    const errors: string[] = [];
    const { child, exited } = this.launch(args, options.cwd, false, options.quiet, (record) => {
      if (record.type === "result") {
        results.set(record.kind, record.data);
      } else if (record.type === "message" && record.level === "error") {
        errors.push(record.text);
      }
      options.onRecord?.(record);
    });
    const cancel = options.token?.onCancellationRequested(() => child.kill());
    try {
      const code = await exited;
      return { code, results, errors };
    } finally {
      cancel?.dispose();
    }
  }

  session(args: readonly string[], cwd?: string): Session {
    const records = new vscode.EventEmitter<CliRecord>();
    const lines = new vscode.EventEmitter<string>();
    const { child, exited } = this.launch(
      args,
      cwd,
      true,
      false,
      (record) => {
        records.fire(record);
      },
      (line) => {
        lines.fire(line);
      },
    );
    const input = child.stdin;
    input?.on("error", (error) => {
      this.log.warn(`${this.executable()} stdin: ${String(error)}`);
    });
    void exited
      .catch(() => undefined)
      .finally(() => {
        records.dispose();
        lines.dispose();
      });
    return {
      onRecord: records.event,
      onLine: lines.event,
      exited,
      write: (text) => {
        if (input?.writable) {
          input.write(text);
        }
      },
      close: () => {
        input?.end();
      },
      kill: () => {
        child.kill();
      },
    };
  }

  private launch(
    args: readonly string[],
    cwd: string | undefined,
    input: boolean,
    quiet: boolean | undefined,
    onRecord: (record: CliRecord) => void,
    onLine?: (line: string) => void,
  ): { child: ChildProcess; exited: Promise<number | null> } {
    const executable = this.executable();
    const argv = [JSON_FLAG, ...args];
    if (quiet) {
      this.log.trace(`${executable} ${argv.join(" ")}`);
    } else {
      this.log.info(`${executable} ${argv.join(" ")}`);
    }
    const child = spawn(executable, argv, {
      cwd,
      windowsHide: true,
      stdio: [input ? "pipe" : "ignore", "pipe", "pipe"],
    });
    const stdout = new LineSplitter((line) => {
      const record = parseRecord(line);
      if (!record) {
        if (onLine) {
          onLine(line);
        } else if (line.trim()) {
          this.log.info(line);
        }
        return;
      }
      if (record.type === "message" && !(quiet && record.level !== "error")) {
        this.logMessage(record.level, record.text);
      }
      onRecord(record);
    });
    const stderr = new LineSplitter((line) => {
      if (line.trim()) {
        this.log.warn(line);
      }
    });
    child.stdout?.setEncoding("utf8").on("data", (chunk: string) => {
      stdout.push(chunk);
    });
    child.stderr?.setEncoding("utf8").on("data", (chunk: string) => {
      stderr.push(chunk);
    });
    const exited = new Promise<number | null>((resolve, reject) => {
      child.on("error", (error) => {
        reject(new CliError(`Could not run ${executable}: ${String(error)}`));
      });
      child.on("close", (code) => {
        stdout.flush();
        stderr.flush();
        resolve(code);
      });
    });
    return { child, exited };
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
