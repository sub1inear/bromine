import * as vscode from "vscode";
import type { Edit, EditResult, ExportResult, Route } from "../../../ui/path/protocol";
import type { Library } from "../../../ui/shared/libraries";
import type { Cli, Session } from "../shared/cli";

const SERVE_ARGS = ["path", "serve", "--stdio"];

export interface RouteSource {
  readonly file: string;
  readonly text: string;
  readonly dialect?: Library;
}

interface Pending {
  readonly resolve: (value: unknown) => void;
  readonly reject: (error: Error) => void;
}

interface Response {
  readonly id: number;
  readonly result?: unknown;
  readonly error?: { readonly message: string };
}

function parseResponse(line: string): Response | undefined {
  let value: unknown;
  try {
    value = JSON.parse(line);
  } catch {
    return undefined;
  }
  if (typeof value !== "object" || value === null || !("id" in value)) {
    return undefined;
  }
  return typeof value.id === "number" ? (value as Response) : undefined;
}

export class PathServer implements vscode.Disposable {
  private session: Session | undefined;
  private nextId = 0;
  private readonly pending = new Map<number, Pending>();

  constructor(
    private readonly cli: Cli,
    private readonly cliReady: () => Promise<void>,
    private readonly log: vscode.LogOutputChannel,
  ) {}

  routes(source: RouteSource): Promise<Route[]> {
    return this.request("routes", source) as Promise<Route[]>;
  }

  route(source: RouteSource, name: string): Promise<Route> {
    return this.request("route", { ...source, name }) as Promise<Route>;
  }

  edit(source: RouteSource, name: string, edit: Edit): Promise<EditResult> {
    return this.request("edit", { ...source, name, edit }) as Promise<EditResult>;
  }

  create(source: RouteSource, name: string): Promise<EditResult> {
    return this.request("create", { ...source, name }) as Promise<EditResult>;
  }

  export(source: RouteSource, name: string, to: string): Promise<ExportResult> {
    return this.request("export", { ...source, name, to }) as Promise<ExportResult>;
  }

  dispose(): void {
    this.session?.close();
    this.session = undefined;
    this.failAll(new Error("the path server was stopped"));
  }

  private async request(method: string, params: unknown): Promise<unknown> {
    await this.cliReady();
    const session = this.start();
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      session.write(`${JSON.stringify({ id, method, params })}\n`);
    });
  }

  private start(): Session {
    if (this.session) {
      return this.session;
    }
    const session = this.cli.session(SERVE_ARGS);
    this.session = session;
    session.onLine((line) => {
      this.receive(line);
    });
    session.onRecord((record) => {
      if (record.type === "message" && record.level === "error") {
        this.failAll(new Error(record.text));
      }
    });
    const ended = (reason: string): void => {
      if (this.session === session) {
        this.session = undefined;
      }
      this.failAll(new Error(reason));
    };
    session.exited.then(
      (code) => {
        ended(`the path server exited with code ${String(code)}`);
      },
      (error: unknown) => {
        ended(String(error));
      },
    );
    return session;
  }

  private receive(line: string): void {
    const response = parseResponse(line);
    if (!response) {
      if (line.trim()) {
        this.log.warn(`path serve: ${line}`);
      }
      return;
    }
    const pending = this.pending.get(response.id);
    if (!pending) {
      return;
    }
    this.pending.delete(response.id);
    if (response.error) {
      pending.reject(new Error(response.error.message));
    } else {
      pending.resolve(response.result);
    }
  }

  private failAll(error: Error): void {
    for (const pending of this.pending.values()) {
      pending.reject(error);
    }
    this.pending.clear();
  }
}
