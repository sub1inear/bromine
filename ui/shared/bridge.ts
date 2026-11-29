import { type FromUi, STATE_ELEMENT_ID, type ToUi, type UiApp, type UiState } from "./envelope";
import { type SiteControls, SiteHost } from "./site/host";

export type BridgeStatus = "connecting" | "open" | "closed";

export type Listener<T> = (value: T) => void;
export type Unsubscribe = () => void;

export interface HostBridge {
  readonly status: BridgeStatus;
  readonly canOpenWindows: boolean;
  readonly site: SiteControls | null;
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

const STORAGE_PREFIX = "bromine.ui.";

export class Listeners<T> {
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

function parseState(text: string | null | undefined): Record<string, unknown> {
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
  abstract readonly site: SiteControls | null;
  protected readonly messages = new Listeners<unknown>();
  protected readonly statuses = new Listeners<BridgeStatus>();

  constructor(private readonly state: Record<string, unknown>) {}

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
    this.storeState?.(this.state);
    this.post({ kind: "state", key, value });
  }

  protected storeState?(state: Record<string, unknown>): void;

  protected abstract post(envelope: FromUi): void;
}

class VsCodeBridge extends Bridge {
  readonly status: BridgeStatus = "open";
  readonly canOpenWindows = false;
  readonly site = null;

  constructor(private readonly api: VsCodeApi) {
    super(parseState(document.getElementById(STATE_ELEMENT_ID)?.textContent));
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

class SiteBridge extends Bridge {
  status: BridgeStatus = "connecting";
  readonly canOpenWindows = true;
  readonly site: SiteHost;

  constructor(private readonly app: UiApp) {
    super(parseState(localStorage.getItem(`${STORAGE_PREFIX}${app}`)));
    this.site = new SiteHost(app, (message) => {
      this.messages.emit(message);
    });
    this.site.onOpen(() => {
      this.status = "open";
      this.statuses.emit(this.status);
    });
  }

  protected storeState(state: Record<string, unknown>): void {
    localStorage.setItem(`${STORAGE_PREFIX}${this.app}`, JSON.stringify(state));
  }

  protected post(envelope: FromUi): void {
    if (envelope.kind === "message") {
      this.site.send(envelope.message);
    }
  }
}

export function connectHost(app: UiApp): HostBridge {
  if (typeof acquireVsCodeApi === "function") {
    return new VsCodeBridge(acquireVsCodeApi());
  }
  return new SiteBridge(app);
}
