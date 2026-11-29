import * as vscode from "vscode";
import type { Cli, Session } from "../shared/cli";
import { UiPanel } from "../shared/uiPanel";

const SERVE_ARGS = ["scope", "serve", "--stdio"];
const PROJECT_FLAG = "--project";
const PORT_FLAG = "--port";
const EXEC_FLAG = "--exec";
const LINE_END = "\n";

export type ScopeSource =
  | { readonly kind: "brain"; readonly port: string }
  | { readonly kind: "program"; readonly program: string };

export interface ScopeHostServices {
  readonly cli: Cli;
  readonly cliReady: () => Promise<void>;
  readonly log: vscode.LogOutputChannel;
  readonly project: () => string | undefined;
}

function sourceArgs(source: ScopeSource | null): string[] {
  if (!source) {
    return [];
  }
  return source.kind === "brain" ? [PORT_FLAG, source.port] : [EXEC_FLAG, source.program];
}

function parse(line: string): unknown {
  try {
    return JSON.parse(line) as unknown;
  } catch {
    return undefined;
  }
}

export class ScopeHost implements vscode.Disposable {
  private panel: UiPanel | undefined;
  private session: Session | undefined;
  private source: ScopeSource | null = null;
  private readonly pending: string[] = [];

  constructor(
    private readonly context: vscode.ExtensionContext,
    private readonly services: ScopeHostServices,
  ) {}

  async open(source: ScopeSource | null): Promise<void> {
    const reuse = this.panel !== undefined && this.session !== undefined && source === null;
    this.attach();
    if (reuse) {
      return;
    }
    this.source = source ?? this.source;
    await this.restart();
  }

  dispose(): void {
    this.stop();
    this.panel?.dispose();
  }

  private attach(): void {
    const panel = UiPanel.show(this.context, "scope");
    if (panel === this.panel) {
      return;
    }
    this.panel = panel;
    const received = panel.onMessage((message) => {
      this.forward(message);
    });
    panel.onDidDispose(() => {
      received.dispose();
      if (this.panel === panel) {
        this.panel = undefined;
        this.source = null;
        this.stop();
      }
    });
  }

  private forward(message: unknown): void {
    const line = `${JSON.stringify(message)}${LINE_END}`;
    if (this.session) {
      this.session.write(line);
    } else {
      this.pending.push(line);
    }
  }

  private stop(): void {
    const session = this.session;
    this.session = undefined;
    this.pending.length = 0;
    session?.close();
  }

  private async restart(): Promise<void> {
    this.stop();
    await this.services.cliReady();
    if (!this.panel) {
      return;
    }
    const project = this.services.project();
    const args = [
      ...SERVE_ARGS,
      ...(project ? [PROJECT_FLAG, project] : []),
      ...sourceArgs(this.source),
    ];
    const session = this.services.cli.session(args, project);
    this.session = session;
    session.onLine((line) => {
      if (this.session !== session) {
        return;
      }
      const message = parse(line);
      if (message === undefined) {
        if (line.trim()) {
          this.services.log.warn(`scope serve: ${line}`);
        }
        return;
      }
      this.panel?.post(message);
    });
    session.onRecord((record) => {
      if (this.session === session && record.type === "message" && record.level === "error") {
        this.panel?.post({ type: "error", message: record.text });
      }
    });
    void session.exited.then(
      (code) => {
        if (this.session === session) {
          this.session = undefined;
          this.panel?.post({
            type: "error",
            message: `The Scope session ended (exit code ${String(code)})`,
          });
        }
      },
      (error: unknown) => {
        if (this.session === session) {
          this.session = undefined;
          this.panel?.post({ type: "error", message: String(error) });
        }
      },
    );
    for (const line of this.pending.splice(0)) {
      session.write(line);
    }
  }
}
