/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import { execFile } from "node:child_process";
import * as fs from "node:fs/promises";
import * as path from "node:path";
import * as vscode from "vscode";
import type { Activity } from "./activity";
import type { Bootstrap } from "./bootstrap";
import type { Cli } from "./cli";
import type { Project, Projects } from "./project";

const ADDRESS = /\b0x[0-9a-fA-F]{8}\b/g;
const HEX = 16;
const COLD_START = 0x03800000;
const HOT_START = 0x07800000;
const IMAGE_END = 0x08000000;
const BIN_DIRECTORY = "bin";
const MONOLITH_BIN = "monolith.bin";
const MONOLITH_ELF = "monolith.elf";
const HOT_BIN = "hot.package.bin";
const HOT_ELF = "hot.package.elf";
const COLD_ELF = "cold.package.elf";
const ADDR2LINE = "arm-none-eabi-addr2line";
const TOOLCHAIN_PATH = ["toolchain", "path"];
const TOOLCHAIN_PATH_KIND = "toolchain-path";
const UNKNOWN = "??";
const LOCATION = /^(.*):(\d+)(?: \(discriminator \d+\))?$/;
const FIRST_LINE = 1;

interface Frame {
  readonly function: string;
  readonly file: string;
  readonly line: number;
}

interface AddressLink extends vscode.TerminalLink {
  readonly address: number;
}

function inImage(address: number): boolean {
  return address >= COLD_START && address < IMAGE_END;
}

async function modified(file: string): Promise<number | undefined> {
  try {
    return (await fs.stat(file)).mtimeMs;
  } catch {
    return undefined;
  }
}

async function elfFor(project: Project, address: number): Promise<string | undefined> {
  const bin = path.join(project.root.fsPath, BIN_DIRECTORY);
  const hot = await modified(path.join(bin, HOT_BIN));
  const monolith = await modified(path.join(bin, MONOLITH_BIN));
  const packaged = hot !== undefined && (monolith === undefined || hot > monolith);
  const name = packaged ? (address >= HOT_START ? HOT_ELF : COLD_ELF) : MONOLITH_ELF;
  const file = path.join(bin, name);
  return (await modified(file)) === undefined ? undefined : file;
}

function parseFrames(output: string): Frame[] {
  const lines = output.split(/\r?\n/).filter((line) => line.length > 0);
  const frames: Frame[] = [];
  for (let i = 0; i + 1 < lines.length; i += 2) {
    const location = LOCATION.exec(lines[i + 1] ?? "");
    frames.push({
      function: lines[i] ?? UNKNOWN,
      file: location?.[1] ?? UNKNOWN,
      line: Number(location?.[2] ?? 0),
    });
  }
  return frames;
}

export class Symbolizer implements vscode.Disposable {
  private tool: Promise<string> | undefined;
  private readonly disposables: vscode.Disposable[] = [];

  constructor(
    private readonly cli: Cli,
    private readonly bootstrap: Bootstrap,
    private readonly projects: Projects,
    private readonly activity: Activity,
    private readonly log: vscode.LogOutputChannel,
  ) {
    const provider: vscode.TerminalLinkProvider<AddressLink> = {
      provideTerminalLinks: (context) => this.links(context.line),
      handleTerminalLink: (link) => this.reveal(link.address),
    };
    this.disposables.push(
      vscode.window.registerTerminalLinkProvider(provider),
      vscode.commands.registerCommand("bromine.symbolize", () => this.prompt()),
      vscode.commands.registerCommand("bromine.revealAddress", (arg: unknown) => {
        const text = typeof arg === "string" ? arg : "";
        const address = Number.parseInt(text, HEX);
        return inImage(address) ? this.reveal(address) : Promise.resolve();
      }),
    );
  }

  dispose(): void {
    for (const disposable of this.disposables) {
      disposable.dispose();
    }
  }

  private links(line: string): AddressLink[] {
    if (!this.projects.active) {
      return [];
    }
    return [...line.matchAll(ADDRESS)].flatMap((match) => {
      const address = Number.parseInt(match[0], HEX);
      return inImage(address)
        ? [
            Object.assign(new vscode.TerminalLink(match.index, match[0].length, "Show source"), {
              address,
            }),
          ]
        : [];
    });
  }

  private async prompt(): Promise<void> {
    const text = await vscode.window.showInputBox({
      title: "Go to Address",
      prompt: "Address from a fault report or stack trace",
      placeHolder: "0x07800abc",
      validateInput: (value) => {
        const address = Number.parseInt(value.trim(), HEX);
        return Number.isNaN(address) || !inImage(address)
          ? "Not an address in a V5 program (0x03800000-0x07ffffff)"
          : undefined;
      },
    });
    if (text) {
      await this.reveal(Number.parseInt(text.trim(), HEX));
    }
  }

  private async reveal(address: number): Promise<void> {
    const hex = `0x${address.toString(HEX).padStart(8, "0")}`;
    const project = this.projects.require();
    if (!project) {
      return;
    }
    const elf = await elfFor(project, address);
    if (!elf) {
      this.activity.inform(`Build ${project.name} to look up ${hex}`);
      return;
    }
    let frames: Frame[];
    try {
      frames = parseFrames(await this.addr2line(elf, hex));
    } catch (error) {
      this.tool = undefined;
      this.log.error(`${ADDR2LINE}: ${String(error)}`);
      this.activity.fail(`Couldn't look up ${hex}`, String(error), () => {
        this.log.show();
      });
      return;
    }
    const known = frames.filter((frame) => frame.function !== UNKNOWN || frame.file !== UNKNOWN);
    if (known.length === 0) {
      this.activity.inform(`${hex} is not in ${path.basename(elf)}`);
      return;
    }
    const frame =
      known.length === 1
        ? known[0]
        : (
            await vscode.window.showQuickPick(
              known.map((entry, index) => ({
                label: entry.function,
                description: `${path.basename(entry.file)}:${String(entry.line)}`,
                detail: index === 0 ? "Inlined here" : "Inlined into",
                entry,
              })),
              { title: hex },
            )
          )?.entry;
    if (frame) {
      await this.open(project, frame, hex);
    }
  }

  private async open(project: Project, frame: Frame, hex: string): Promise<void> {
    const file = path.resolve(project.root.fsPath, frame.file);
    if (frame.file === UNKNOWN || (await modified(file)) === undefined) {
      this.activity.inform(
        `${hex} is in ${frame.function}`,
        `${hex}: ${frame.function} (${path.basename(frame.file)}:${String(frame.line)}), outside the project`,
      );
      return;
    }
    const line = Math.max(frame.line, FIRST_LINE) - FIRST_LINE;
    const position = new vscode.Position(line, 0);
    await vscode.window.showTextDocument(vscode.Uri.file(file), {
      selection: new vscode.Range(position, position),
    });
  }

  private addr2line(elf: string, address: string): Promise<string> {
    return this.findTool().then(
      (tool) =>
        new Promise<string>((resolve, reject) => {
          execFile(
            tool,
            ["-f", "-C", "-i", "-e", elf, address],
            { windowsHide: true },
            (error, stdout) => {
              if (error) {
                reject(new Error(error.message));
              } else {
                resolve(stdout);
              }
            },
          );
        }),
    );
  }

  private findTool(): Promise<string> {
    this.tool ??= (async () => {
      await this.bootstrap.ready();
      const executable = process.platform === "win32" ? `${ADDR2LINE}.exe` : ADDR2LINE;
      try {
        const outcome = await this.cli.run(TOOLCHAIN_PATH, { quiet: true });
        const data = outcome.results.get(TOOLCHAIN_PATH_KIND);
        const directories =
          typeof data === "object" && data !== null && "directories" in data
            ? data.directories
            : undefined;
        for (const directory of Array.isArray(directories) ? directories : []) {
          const candidate = path.join(String(directory), executable);
          if ((await modified(candidate)) !== undefined) {
            return candidate;
          }
        }
      } catch (error) {
        this.log.warn(`Could not find the toolchain: ${String(error)}`);
      }
      return executable;
    })();
    return this.tool;
  }
}
