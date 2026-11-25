/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import { spawn } from "node:child_process";
import { createHash, randomUUID } from "node:crypto";
import { createWriteStream } from "node:fs";
import * as fs from "node:fs/promises";
import * as https from "node:https";
import type { IncomingMessage } from "node:http";
import * as path from "node:path";
import { pipeline } from "node:stream/promises";
import * as vscode from "vscode";
import { type Cli, type CliRecord, CliError } from "./cli";
import * as pin from "./pin.json";

const RELEASES = "https://github.com/sub1inear/bromine-os/releases/download";
const TAG_PREFIX = "cli-v";
const CLI_DIRECTORY = "cli";
const STAGING_PREFIX = ".staging-";
const WINDOWS_TAR = ["System32", "tar.exe"];
const DEFAULT_SYSTEM_ROOT = "C:\\Windows";
const EXECUTABLE_MODE = 0o755;
const MAX_REDIRECTS = 8;
const HTTP_OK = 200;
const HTTP_REDIRECT_MIN = 300;
const HTTP_REDIRECT_MAX = 399;
const PERCENT = 100;
const TOOLCHAIN_LIST = ["toolchain", "list"];
const TOOLCHAIN_INSTALL = ["toolchain", "install"];
const TOOLCHAIN_LIST_KIND = "toolchain-list";
const NOTIFICATION_TITLE = "Bromine";
const RETRY = "Retry";
const SHOW_OUTPUT = "Show Output";
const SHOW_OUTPUT_COMMAND = "bromine.showOutput";

const TARGETS: Readonly<Record<string, string>> = {
  "win32-x64": "x86_64-pc-windows-msvc",
  "win32-arm64": "x86_64-pc-windows-msvc",
  "darwin-arm64": "aarch64-apple-darwin",
  "darwin-x64": "x86_64-apple-darwin",
  "linux-x64": "x86_64-unknown-linux-musl",
  "linux-arm64": "aarch64-unknown-linux-musl",
};

const HASHES: Readonly<Record<string, string | undefined>> = pin.sha256;

interface Release {
  readonly version: string;
  readonly target: string;
  readonly sha256: string;
}

interface ToolchainRow {
  readonly installed: boolean;
  readonly pinned: boolean;
}

type Report = (message: string, fraction?: number) => void;

function isWindows(): boolean {
  return process.platform === "win32";
}

function executableName(): string {
  return isWindows() ? "bromine.exe" : "bromine";
}

function archiveName(release: Release): string {
  const extension = isWindows() ? "zip" : "tar.gz";
  return `bromine-${release.version}-${release.target}.${extension}`;
}

function pinnedRelease(): Release | undefined {
  const target = TARGETS[`${process.platform}-${process.arch}`];
  const sha256 = target ? HASHES[target] : undefined;
  return target && sha256 ? { version: pin.version, target, sha256 } : undefined;
}

function tarExecutable(): string {
  if (!isWindows()) {
    return "tar";
  }
  return path.join(process.env.SystemRoot ?? DEFAULT_SYSTEM_ROOT, ...WINDOWS_TAR);
}

async function exists(file: string): Promise<boolean> {
  try {
    await fs.access(file);
    return true;
  } catch {
    return false;
  }
}

function request(url: string, redirects = 0): Promise<IncomingMessage> {
  return new Promise((resolve, reject) => {
    https
      .get(url, (response) => {
        const status = response.statusCode ?? 0;
        const location = response.headers.location;
        if (status >= HTTP_REDIRECT_MIN && status <= HTTP_REDIRECT_MAX && location) {
          response.resume();
          if (redirects >= MAX_REDIRECTS) {
            reject(new Error(`${url}: too many redirects`));
            return;
          }
          resolve(request(new URL(location, url).toString(), redirects + 1));
          return;
        }
        if (status !== HTTP_OK) {
          response.resume();
          reject(new Error(`${url}: HTTP ${String(status)}`));
          return;
        }
        resolve(response);
      })
      .on("error", reject);
  });
}

async function download(
  url: string,
  destination: string,
  sha256: string,
  report: Report,
): Promise<void> {
  const response = await request(url);
  const total = Number(response.headers["content-length"]) || undefined;
  const hash = createHash("sha256");
  let done = 0;
  response.on("data", (chunk: Buffer) => {
    hash.update(chunk);
    done += chunk.length;
    if (total) {
      report("Downloading", done / total);
    }
  });
  await pipeline(response, createWriteStream(destination));
  const actual = hash.digest("hex");
  if (actual !== sha256) {
    throw new Error(`${path.basename(url)}: SHA-256 is ${actual}, expected ${sha256}`);
  }
}

function extract(archive: string, destination: string): Promise<void> {
  return new Promise((resolve, reject) => {
    const tar = tarExecutable();
    let detail = "";
    const child = spawn(tar, ["-xf", archive, "-C", destination], {
      windowsHide: true,
      stdio: ["ignore", "ignore", "pipe"],
    });
    child.stderr.setEncoding("utf8").on("data", (chunk: string) => {
      detail += chunk;
    });
    child.on("error", reject);
    child.on("close", (code) => {
      if (code === 0) {
        resolve();
      } else {
        reject(new Error(`${tar} exited with code ${String(code)}: ${detail.trim()}`));
      }
    });
  });
}

export class Bootstrap {
  private running: Promise<void> | undefined;
  private cliStep: Promise<void> | undefined;

  constructor(
    private readonly storage: vscode.Uri,
    private readonly cli: Cli,
    private readonly log: vscode.LogOutputChannel,
  ) {}

  start(): Promise<void> {
    this.running ??= this.setup().finally(() => {
      this.running = undefined;
    });
    return this.running;
  }

  ready(): Promise<void> {
    return this.running ?? Promise.resolve();
  }

  cliReady(): Promise<void> {
    return this.cliStep?.catch(() => undefined) ?? Promise.resolve();
  }

  private async setup(): Promise<void> {
    try {
      this.cliStep = this.ensureCli();
      await this.cliStep;
      const version = await this.cli.version();
      if (!version) {
        throw new Error(`${this.cli.executable()} could not be run`);
      }
      this.log.info(`CLI: ${this.cli.executable()} ${version}`);
      await this.ensureToolchain();
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      this.log.error(`Setup failed: ${message}`);
      void vscode.window
        .showErrorMessage(`Bromine setup failed: ${message}`, RETRY, SHOW_OUTPUT)
        .then((choice) => {
          if (choice === RETRY) {
            void this.start();
          } else if (choice === SHOW_OUTPUT) {
            void vscode.commands.executeCommand(SHOW_OUTPUT_COMMAND);
          }
        });
    }
  }

  private async ensureCli(): Promise<void> {
    if (this.cli.configured()) {
      return;
    }
    const release = pinnedRelease();
    if (!release) {
      this.log.warn(
        `No bromine ${pin.version} release is pinned for ${process.platform}-${process.arch}; using ${this.cli.executable()} from PATH`,
      );
      return;
    }
    const root = path.join(this.storage.fsPath, CLI_DIRECTORY);
    const directory = path.join(root, release.version);
    const executable = path.join(directory, executableName());
    if (!(await exists(executable))) {
      await vscode.window.withProgress(
        {
          location: vscode.ProgressLocation.Notification,
          title: `${NOTIFICATION_TITLE}: installing bromine ${release.version}`,
        },
        async (progress) => {
          let reported = 0;
          await this.install(release, root, directory, (message, fraction) => {
            const percent = fraction === undefined ? reported : Math.floor(fraction * PERCENT);
            progress.report({ message, increment: percent - reported });
            reported = percent;
          });
        },
      );
    }
    this.cli.useManaged(executable);
    await this.removeOtherVersions(root, release.version);
  }

  private async install(
    release: Release,
    root: string,
    directory: string,
    report: Report,
  ): Promise<void> {
    const staging = path.join(root, `${STAGING_PREFIX}${randomUUID()}`);
    await fs.mkdir(staging, { recursive: true });
    try {
      const name = archiveName(release);
      const archive = path.join(staging, name);
      const url = `${RELEASES}/${TAG_PREFIX}${release.version}/${name}`;
      this.log.info(`Downloading ${url}`);
      await download(url, archive, release.sha256, report);
      report("Unpacking");
      await extract(archive, staging);
      const unpacked = path.join(staging, `bromine-${release.version}-${release.target}`);
      if (!isWindows()) {
        await fs.chmod(path.join(unpacked, executableName()), EXECUTABLE_MODE);
      }
      try {
        await fs.rename(unpacked, directory);
      } catch (error) {
        if (!(await exists(path.join(directory, executableName())))) {
          throw error;
        }
      }
      this.log.info(`Installed bromine ${release.version} in ${directory}`);
    } finally {
      await fs.rm(staging, { recursive: true, force: true });
    }
  }

  private async removeOtherVersions(root: string, keep: string): Promise<void> {
    const entries = await fs.readdir(root, { withFileTypes: true });
    for (const entry of entries) {
      if (!entry.isDirectory() || entry.name === keep || entry.name.startsWith(STAGING_PREFIX)) {
        continue;
      }
      try {
        await fs.rm(path.join(root, entry.name), { recursive: true, force: true });
        this.log.info(`Removed bromine ${entry.name}`);
      } catch (error) {
        this.log.warn(`Could not remove bromine ${entry.name}: ${String(error)}`);
      }
    }
  }

  private async ensureToolchain(): Promise<void> {
    const list = await this.cli.runChecked(TOOLCHAIN_LIST);
    const rows = list.results.get(TOOLCHAIN_LIST_KIND);
    const complete =
      Array.isArray(rows) && (rows as ToolchainRow[]).every((row) => !row.pinned || row.installed);
    if (complete) {
      return;
    }
    await vscode.window.withProgress(
      {
        location: vscode.ProgressLocation.Notification,
        title: `${NOTIFICATION_TITLE}: installing the toolchain`,
        cancellable: true,
      },
      async (progress, token) => {
        const onRecord = (record: CliRecord): void => {
          if (record.type !== "progress") {
            return;
          }
          const percent = record.total
            ? ` ${String(Math.floor((record.done / record.total) * PERCENT))}%`
            : "";
          progress.report({ message: `${record.task}${percent}` });
        };
        try {
          await this.cli.runChecked(TOOLCHAIN_INSTALL, { token, onRecord });
        } catch (error) {
          if (token.isCancellationRequested && error instanceof CliError) {
            this.log.warn("Toolchain install cancelled");
            return;
          }
          throw error;
        }
      },
    );
  }
}
