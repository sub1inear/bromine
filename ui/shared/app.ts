import { connectHost, type HostBridge } from "./bridge";
import type { UiApp } from "./envelope";
import { h, mount } from "./dom";
import { applyTheme } from "./theme";

export interface AppOptions {
  readonly app: UiApp;
  readonly title: string;
}

export interface App {
  readonly body: HTMLElement;
  readonly host: HostBridge;
}

export function startApp(options: AppOptions): App {
  applyTheme();
  document.title = options.title;
  const body = h("div", { class: "app-body" });
  mount([h("div", { class: "app" }, body)]);
  return { body, host: connectHost(options.app) };
}
