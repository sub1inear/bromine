import type { FromUi, ToUi, UiApp } from "./envelope";

export type BridgeStatus = "connecting" | "open" | "closed";

export type Listener<T> = (value: T) => void;
export type Unsubscribe = () => void;

export interface HostBridge {
  readonly status: BridgeStatus;
  send(message: unknown): void;
  onMessage(listener: Listener<unknown>): Unsubscribe;
  onStatus(listener: Listener<BridgeStatus>): Unsubscribe;
  loadState(key: string): unknown;
  saveState(key: string, value: unknown): void;
}

interface VsCodeApi {
  postMessage(message: FromUi): void;
  getState(): unknown;
  setState(state: unknown): void;
}

declare const acquireVsCodeApi: (() => VsCodeApi) | undefined;

const SOCKET_PATH = "socket/";
const SECURE_PROTOCOL = "https:";
const STORAGE_PREFIX = "bromine.";

class Listeners<T> {
  private readonly listeners = new Set<Listener<T>>();

  add(listener: Listener<T>): Unsubscribe {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  }

  emit(value: T): void {
    for (const listener of this.listeners) {
      listener(value);
    }
  }
}

function isToUi(value: unknown): value is ToUi {
  return typeof value === "object" && value !== null && "kind" in value && value.kind === "message";
}

function stateRecord(state: unknown): Record<string, unknown> {
  return typeof state === "object" && state !== null ? (state as Record<string, unknown>) : {};
}

class VsCodeBridge implements HostBridge {
  readonly status: BridgeStatus = "open";
  private readonly messages = new Listeners<unknown>();
  private readonly statuses = new Listeners<BridgeStatus>();

  constructor(private readonly api: VsCodeApi) {
    window.addEventListener("message", (event: MessageEvent<unknown>) => {
      if (isToUi(event.data)) {
        this.messages.emit(event.data.message);
      }
    });
    api.postMessage({ kind: "ready" });
  }

  send(message: unknown): void {
    this.api.postMessage({ kind: "message", message });
  }

  onMessage(listener: Listener<unknown>): Unsubscribe {
    return this.messages.add(listener);
  }

  onStatus(listener: Listener<BridgeStatus>): Unsubscribe {
    return this.statuses.add(listener);
  }

  loadState(key: string): unknown {
    return stateRecord(this.api.getState())[key];
  }

  saveState(key: string, value: unknown): void {
    this.api.setState({ ...stateRecord(this.api.getState()), [key]: value });
  }
}

class SocketBridge implements HostBridge {
  status: BridgeStatus = "connecting";
  private readonly socket: WebSocket;
  private readonly pending: string[] = [];
  private readonly messages = new Listeners<unknown>();
  private readonly statuses = new Listeners<BridgeStatus>();

  constructor(url: URL) {
    this.socket = new WebSocket(url);
    this.socket.addEventListener("open", () => {
      for (const text of this.pending.splice(0)) {
        this.socket.send(text);
      }
      this.setStatus("open");
    });
    this.socket.addEventListener("close", () => {
      this.pending.length = 0;
      this.setStatus("closed");
    });
    this.socket.addEventListener("message", (event: MessageEvent<unknown>) => {
      if (typeof event.data === "string") {
        this.messages.emit(JSON.parse(event.data));
      }
    });
  }

  send(message: unknown): void {
    const text = JSON.stringify(message);
    if (this.status === "open") {
      this.socket.send(text);
    } else if (this.status === "connecting") {
      this.pending.push(text);
    }
  }

  onMessage(listener: Listener<unknown>): Unsubscribe {
    return this.messages.add(listener);
  }

  onStatus(listener: Listener<BridgeStatus>): Unsubscribe {
    return this.statuses.add(listener);
  }

  loadState(key: string): unknown {
    const text = localStorage.getItem(`${STORAGE_PREFIX}${key}`);
    return text === null ? undefined : JSON.parse(text);
  }

  saveState(key: string, value: unknown): void {
    localStorage.setItem(`${STORAGE_PREFIX}${key}`, JSON.stringify(value));
  }

  private setStatus(status: BridgeStatus): void {
    this.status = status;
    this.statuses.emit(status);
  }
}

function socketUrl(app: UiApp): URL {
  const url = new URL(`${SOCKET_PATH}${app}`, document.baseURI);
  url.protocol = location.protocol === SECURE_PROTOCOL ? "wss:" : "ws:";
  url.search = "";
  url.hash = "";
  return url;
}

export function connectHost(app: UiApp): HostBridge {
  if (typeof acquireVsCodeApi === "function") {
    return new VsCodeBridge(acquireVsCodeApi());
  }
  return new SocketBridge(socketUrl(app));
}
