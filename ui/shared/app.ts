import { connectHost, type HostBridge } from "./bridge";
import type { UiApp } from "./envelope";
import { h, icon, mount } from "./dom";
import { applyTheme } from "./theme";

export interface AppOptions {
  readonly app: UiApp;
  readonly title: string;
  readonly icon: string;
}

export interface App {
  readonly body: HTMLElement;
  readonly host: HostBridge;
}

export function startApp(options: AppOptions): App {
  applyTheme();
  document.title = options.title;
  const body = h("div", { class: "app-body" });
  mount([
    h(
      "div",
      { class: "app" },
      h(
        "header",
        { class: "app-header" },
        icon(options.icon),
        h("span", { class: "app-title" }, options.title),
      ),
      body,
    ),
  ]);
  return { body, host: connectHost(options.app) };
}
