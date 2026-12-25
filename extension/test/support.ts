import * as assert from "node:assert/strict";
import * as fs from "node:fs";
import * as path from "node:path";
import * as vscode from "vscode";

const PATIENCE = 10_000;
const POLL = 20;

function directory(name: string): string {
  const value = process.env[name];
  assert.ok(value, `${name} is not set`);
  return value;
}

export const temporary = directory("BROMINE_TEST");
export const workspace = vscode.Uri.file(path.join(temporary, "workspace")).fsPath;
export const alpha = path.join(workspace, "alpha");
const replies = directory("BROMINE_FAKE");
const calls = path.join(replies, "calls.txt");

export type Test = () => Promise<void>;

export function sleep(milliseconds: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, milliseconds));
}

export async function until<T>(what: string, find: () => T | undefined): Promise<T> {
  const deadline = Date.now() + PATIENCE;
  for (;;) {
    const found = find();
    if (found !== undefined && found !== false) {
      return found;
    }
    assert.ok(Date.now() < deadline, `timed out waiting for ${what}`);
    await sleep(POLL);
  }
}

export function reply(command: string, ...lines: readonly unknown[]): void {
  const text = lines.map((line) => (typeof line === "string" ? line : JSON.stringify(line)));
  fs.writeFileSync(path.join(replies, `reply_${command}.txt`), text.join("\n"));
}

export function received(file: string): string {
  const source = path.join(replies, file);
  return fs.existsSync(source) ? fs.readFileSync(source, "utf8") : "";
}

export function forget(): void {
  for (const name of fs.readdirSync(replies)) {
    if (!["reply_--version.txt", "reply_toolchain_list.txt"].includes(name)) {
      fs.rmSync(path.join(replies, name));
    }
  }
}

export function called(): string[][] {
  const text = fs.existsSync(calls) ? fs.readFileSync(calls, "utf8") : "";
  return text
    .split("\n")
    .filter((line) => line && line !== "lsusb")
    .map((line) => line.split("\t"));
}

export const result = (kind: string, data: unknown): unknown => ({ type: "result", kind, data });

export const output = (text: string, stream = "stdout"): unknown => ({
  type: "output",
  stream,
  text,
});

export const failure = (text: string): unknown => ({ type: "message", level: "error", text });

export function plugIn(...ports: readonly string[]): void {
  const devices = ports.map((device) => ({ device, desc: `Port ${device}`, controller: false }));
  reply(
    "lsusb",
    result("lsusb", [
      { device_type: "v5/system", devices },
      { device_type: "v5/user", devices },
    ]),
  );
}

type Prompt =
  | "showErrorMessage"
  | "showInformationMessage"
  | "showWarningMessage"
  | "showQuickPick"
  | "showInputBox"
  | "showOpenDialog"
  | "setStatusBarMessage"
  | "createTerminal";

const restore: (() => void)[] = [];

export function answer(name: Prompt, handler: (...args: never[]) => unknown): unknown[][] {
  const seen: unknown[][] = [];
  const window = vscode.window as unknown as Record<string, unknown>;
  const original = window[name];
  window[name] = (...args: unknown[]) => {
    seen.push(args);
    return (handler as (...values: unknown[]) => unknown)(...args);
  };
  restore.push(() => {
    window[name] = original;
  });
  return seen;
}

export function restorePrompts(): void {
  for (const undo of restore.splice(0).reverse()) {
    undo();
  }
}
