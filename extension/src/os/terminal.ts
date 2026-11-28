/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import * as vscode from "vscode";
import type { Activity } from "../shared/activity";
import type { Bootstrap } from "./bootstrap";
import type { Cli, CliRecord, Session } from "../shared/cli";
import type { CrashLog } from "./crashes";
import type { Devices } from "./device";
import type { Projects } from "./project";

const TERMINAL_NAME = "Brain Terminal";
const TERMINAL_ICON = "terminal";
const USER_PORTS = "v5/user";
const STDERR_STREAM = "serr";
const KERNEL_STREAM = "kdbg";
const RED = "\x1b[31m";
const YELLOW = "\x1b[33m";
const DIM = "\x1b[2m";
const KERNEL_STYLE = "\x1b[42m\x1b[1m";
const RESET = "\x1b[0m";
const CRLF = "\r\n";
const LINE_BREAK = /\r?\n/g;
const ENTER = "\r";
const LINE_FEED = "\n";
const DELETE = "\x7f";
const BACKSPACE = "\b";
const ERASE = "\b \b";
const INTERRUPT = "\x03";
const ESCAPE = "\x1b";
const PRINTABLE = " ";
const CLEAR = "\x1b[2J\x1b[3J\x1b[H";
const KILL_TIMEOUT = 2000;

function terminalText(text: string): string {
  return text.replace(LINE_BREAK, CRLF);
}

function render(record: CliRecord): string {
  switch (record.type) {
    case "output":
      switch (record.stream) {
        case STDERR_STREAM:
          return `${RED}${record.text}${RESET}`;
        case KERNEL_STREAM:
          return `${KERNEL_STYLE}\n\nKERNEL DEBUG:\t${record.text}${RESET}\n`;
        default:
          return record.text;
      }
    case "message":
      switch (record.level) {
        case "debug":
          return "";
        case "info":
          return `${DIM}${record.text}${RESET}\n`;
        case "warning":
          return `${YELLOW}${record.text}${RESET}\n`;
        case "error":
          return `${RED}${record.text}${RESET}\n`;
      }
      break;
    default:
      return "";
  }
}

class BrainPty implements vscode.Pseudoterminal {
  private readonly written = new vscode.EventEmitter<string>();
  private readonly closed = new vscode.EventEmitter<undefined>();
  readonly onDidWrite = this.written.event;
  readonly onDidClose = this.closed.event;
  private session: Session | undefined;
  private kill: ReturnType<typeof setTimeout> | undefined;
  private line = "";
  private stopping = false;
  private disposed = false;
  ended = false;

  constructor(
    private readonly start: () => Session,
    private readonly crashes: CrashLog,
  ) {}

  open(): void {
    const session = this.start();
    this.session = session;
    session.onRecord((record) => {
      if (record.type === "output") {
        this.crashes.feed(record.text);
      }
      this.write(render(record));
    });
    session.exited.then(
      () => {
        this.finish("");
      },
      (error: unknown) => {
        this.finish(error instanceof Error ? error.message : String(error));
      },
    );
  }

  close(): void {
    this.disposed = true;
    this.stop();
    this.written.dispose();
    this.closed.dispose();
  }

  handleInput(data: string): void {
    if (this.ended) {
      this.closed.fire(undefined);
      return;
    }
    if (data.startsWith(ESCAPE)) {
      return;
    }
    for (const char of data) {
      switch (char) {
        case INTERRUPT:
          this.stop();
          return;
        case ENTER:
          this.session?.write(this.line + LINE_FEED);
          this.line = "";
          this.write(LINE_FEED);
          break;
        case DELETE:
        case BACKSPACE:
          if (this.line) {
            this.line = Array.from(this.line).slice(0, -1).join("");
            this.write(ERASE);
          }
          break;
        default:
          if (char >= PRINTABLE) {
            this.line += char;
            this.write(char);
          }
      }
    }
  }

  clear(): void {
    this.line = "";
    this.write(CLEAR);
  }

  private stop(): void {
    if (this.ended || this.stopping || !this.session) {
      return;
    }
    this.stopping = true;
    const session = this.session;
    session.close();
    this.kill = setTimeout(() => {
      session.kill();
    }, KILL_TIMEOUT);
  }

  private finish(detail: string): void {
    clearTimeout(this.kill);
    this.ended = true;
    const reason = detail ? `${RED}${detail}${RESET}\n` : "";
    this.write(`\n${reason}${DIM}Disconnected. Press any key to close.${RESET}\n`);
  }

  private write(text: string): void {
    if (text && !this.disposed) {
      this.written.fire(terminalText(text));
    }
  }
}

export class BrainTerminal implements vscode.Disposable {
  private current: { readonly terminal: vscode.Terminal; readonly pty: BrainPty } | undefined;

  constructor(
    private readonly cli: Cli,
    private readonly bootstrap: Bootstrap,
    private readonly projects: Projects,
    private readonly devices: Devices,
    private readonly crashes: CrashLog,
    private readonly activity: Activity,
  ) {}

  register(): vscode.Disposable[] {
    return [
      vscode.commands.registerCommand("bromine.terminal", () => this.open()),
      vscode.window.onDidCloseTerminal((terminal) => {
        if (terminal === this.current?.terminal) {
          this.current = undefined;
        }
      }),
    ];
  }

  dispose(): void {
    this.current?.terminal.dispose();
  }

  clear(): void {
    this.current?.pty.clear();
  }

  async open(): Promise<void> {
    if (this.current && !this.current.pty.ended) {
      this.current.terminal.show();
      return;
    }
    this.current?.terminal.dispose();
    this.current = undefined;
    await this.bootstrap.ready();
    if ((await this.devices.ports(USER_PORTS)).length === 0) {
      this.activity.inform("Nothing connected; plug in a brain or a controller.");
      return;
    }
    const port = await this.devices.choose(USER_PORTS);
    if (!port) {
      return;
    }
    const cwd = this.projects.active?.root.fsPath;
    const pty = new BrainPty(() => this.cli.session(["terminal", ...port], cwd), this.crashes);
    const terminal = vscode.window.createTerminal({
      name: TERMINAL_NAME,
      pty,
      iconPath: new vscode.ThemeIcon(TERMINAL_ICON),
    });
    this.current = { terminal, pty };
    terminal.show();
  }
}
