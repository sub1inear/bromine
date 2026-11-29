import type { Route, RouteEntry } from "../path/protocol";
import type { HostBridge } from "../shared/bridge";
import type { RouteKey, ToScopeHost } from "./model";

export interface Overlay {
  readonly route: Route | null;
  readonly error: string | null;
}

type Listener = () => void;

const KEY_SEPARATOR = "\n";

function keyOf(route: RouteKey): string {
  return `${route.file}${KEY_SEPARATOR}${route.name}`;
}

export class RouteOverlays {
  private entries: readonly RouteEntry[] = [];
  private readonly overlays = new Map<string, Overlay>();
  private readonly wanted = new Map<string, RouteKey>();
  private readonly listeners = new Set<Listener>();
  private sent = "";

  constructor(private readonly host: HostBridge) {}

  get routes(): readonly RouteEntry[] {
    return this.entries;
  }

  overlay(route: RouteKey): Overlay | undefined {
    return this.overlays.get(keyOf(route));
  }

  want(owner: string, route: RouteKey | null): void {
    if (route) {
      this.wanted.set(owner, route);
    } else {
      this.wanted.delete(owner);
    }
    this.sync();
  }

  receive(message: ToScopeHost): void {
    if (message.type === "routes") {
      this.entries = message.routes;
    } else if (message.type === "overlay") {
      this.overlays.set(keyOf(message), { route: message.route, error: message.error });
    }
    this.notify();
  }

  resend(): void {
    this.sent = "";
    this.sync();
  }

  onChange(listener: Listener): () => void {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  }

  private sync(): void {
    const unique = new Map<string, RouteKey>();
    for (const route of this.wanted.values()) {
      unique.set(keyOf(route), route);
    }
    const keys = [...unique.keys()].sort().join(KEY_SEPARATOR);
    if (keys === this.sent) {
      return;
    }
    this.sent = keys;
    for (const key of this.overlays.keys()) {
      if (!unique.has(key)) {
        this.overlays.delete(key);
      }
    }
    this.host.send({ type: "watchRoutes", routes: [...unique.values()] });
  }

  private notify(): void {
    for (const listener of this.listeners) {
      listener();
    }
  }
}
