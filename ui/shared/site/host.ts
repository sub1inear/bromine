import type { UiApp } from "../envelope";
import { HostModule, type HostReply } from "./module";
import { type Library, PROJECT_ROOT, ROUTE_FILE, Workspace } from "./workspace";

const POLL_MS = 500;
const STARTER_ROUTE = "autonomous";

function describe(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

export interface SiteControls {
  readonly library: Library;
  code(): string;
  paste(text: string): void;
  switchLibrary(library: Library): void;
}

export class SiteHost implements SiteControls {
  private module: HostModule | undefined;
  private readonly workspace = new Workspace();
  private readonly pending: unknown[] = [];
  private readonly opened: (() => void)[] = [];

  constructor(
    private readonly app: UiApp,
    private readonly emit: (message: unknown) => void,
  ) {
    void this.start();
  }

  get library(): Library {
    return this.workspace.library;
  }

  onOpen(listener: () => void): void {
    this.opened.push(listener);
  }

  code(): string {
    return this.workspace.code();
  }

  paste(text: string): void {
    this.workspace.replace(text);
    this.poll();
  }

  switchLibrary(library: Library): void {
    Workspace.switchLibrary(library);
    location.reload();
  }

  send(message: unknown): void {
    if (!this.module) {
      this.pending.push(message);
      return;
    }
    this.deliver(this.module.call({ op: "receive", app: this.app, message }));
  }

  private deliver(reply: HostReply): void {
    if ("error" in reply) {
      this.emit({ type: "error", message: reply.error });
    } else {
      for (const message of reply.messages) {
        this.emit(message);
      }
    }
    this.workspace.save();
  }

  private poll(): void {
    if (this.module) {
      this.deliver(this.module.call({ op: "poll", app: this.app }));
    }
  }

  private async start(): Promise<void> {
    let module: HostModule;
    try {
      module = await HostModule.load(this.workspace.root);
    } catch (error) {
      this.emit({ type: "error", message: `Could not load Bromine: ${describe(error)}` });
      return;
    }
    this.module = module;
    for (const listener of this.opened) {
      listener();
    }
    const fresh = this.workspace.empty;
    this.deliver(
      module.call({
        op: "start",
        app: this.app,
        project: PROJECT_ROOT,
        dialect: this.workspace.library,
      }),
    );
    if (this.app === "path" && fresh) {
      this.send({ type: "create", file: ROUTE_FILE, name: STARTER_ROUTE });
    }
    for (const message of this.pending.splice(0)) {
      this.send(message);
    }
    Workspace.onExternalChange(() => {
      this.workspace.reload();
      this.poll();
    });
    setInterval(() => {
      this.poll();
    }, POLL_MS);
  }
}
