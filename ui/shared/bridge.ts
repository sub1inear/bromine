import { type FromUi, STATE_ELEMENT_ID, type ToUi, type UiApp, type UiState } from "./envelope";

export type BridgeStatus = "connecting" | "open" | "closed";

export type Listener<T> = (value: T) => void;
export type Unsubscribe = () => void;

export interface HostBridge {
  readonly status: BridgeStatus;
  readonly canOpenWindows: boolean;
  send(message: unknown): void;
  onMessage(listener: Listener<unknown>): Unsubscribe;
  onStatus(listener: Listener<BridgeStatus>): Unsubscribe;
  loadState(key: string): unknown;
  saveState(key: string, value: unknown): void;
}

interface VsCodeApi {
  postMessage(message: FromUi): void;
}

declare const acquireVsCodeApi: (() => VsCodeApi) | undefined;

const SOCKET_PATH = "socket/";
const SECURE_PROTOCOL = "https:";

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

function embeddedState(): Record<string, unknown> {
  const text = document.getElementById(STATE_ELEMENT_ID)?.textContent;
  if (!text) {
    return {};
  }
  try {
    const state: unknown = JSON.parse(text);
    return typeof state === "object" && state !== null && !Array.isArray(state)
      ? { ...(state as UiState) }
      : {};
  } catch {
    return {};
  }
}

abstract class Bridge implements HostBridge {
  abstract readonly status: BridgeStatus;
  abstract readonly canOpenWindows: boolean;
  protected readonly messages = new Listeners<unknown>();
  protected readonly statuses = new Listeners<BridgeStatus>();
  private readonly state = embeddedState();

  send(message: unknown): void {
    this.post({ kind: "message", message });
  }

  onMessage(listener: Listener<unknown>): Unsubscribe {
    return this.messages.add(listener);
  }

  onStatus(listener: Listener<BridgeStatus>): Unsubscribe {
    return this.statuses.add(listener);
  }

  loadState(key: string): unknown {
    return this.state[key];
  }

  saveState(key: string, value: unknown): void {
    this.state[key] = value;
    this.post({ kind: "state", key, value });
  }

  protected abstract post(envelope: FromUi): void;
}

class VsCodeBridge extends Bridge {
  readonly status: BridgeStatus = "open";
  readonly canOpenWindows = false;

  constructor(private readonly api: VsCodeApi) {
    super();
    window.addEventListener("message", (event: MessageEvent<unknown>) => {
      if (isToUi(event.data)) {
        this.messages.emit(event.data.message);
      }
    });
    api.postMessage({ kind: "ready" });
  }

  protected post(envelope: FromUi): void {
    this.api.postMessage(envelope);
  }
}

class SocketBridge extends Bridge {
  status: BridgeStatus = "connecting";
  readonly canOpenWindows = true;
  private readonly socket: WebSocket;
  private readonly pending: string[] = [];

  constructor(url: URL) {
    super();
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
      if (typeof event.data !== "string") {
        return;
      }
      const envelope: unknown = JSON.parse(event.data);
      if (isToUi(envelope)) {
        this.messages.emit(envelope.message);
      }
    });
  }

  protected post(envelope: FromUi): void {
    const text = JSON.stringify(envelope);
    if (this.status === "open") {
      this.socket.send(text);
    } else if (this.status === "connecting") {
      this.pending.push(text);
    }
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
