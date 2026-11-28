import { h, icon, mount } from "./dom";
import { applyTheme } from "./theme";

export interface AppOptions {
  readonly title: string;
  readonly icon: string;
}

export function startApp(options: AppOptions): HTMLElement {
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
  return body;
}
