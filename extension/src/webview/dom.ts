/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import type { FromWebview, ToWebview } from "../protocol";

interface VsCodeApi {
  postMessage(message: FromWebview): void;
  getState(): unknown;
  setState(state: unknown): void;
}

declare function acquireVsCodeApi(): VsCodeApi;

const api = acquireVsCodeApi();
const KIB = 1024;
const MIB = KIB * KIB;
const SECOND = 1000;
const MINUTE = 60 * SECOND;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

export type Child = Node | string | false | null | undefined;

export interface Props {
  readonly class?: string;
  readonly title?: string;
  readonly onClick?: (event: Event) => void;
  readonly attrs?: Readonly<Record<string, string>>;
}

export function h<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  props: Props = {},
  ...children: Child[]
): HTMLElementTagNameMap[K] {
  const element = document.createElement(tag);
  if (props.class) {
    element.className = props.class;
  }
  if (props.title) {
    element.title = props.title;
  }
  if (props.onClick) {
    const onClick = props.onClick;
    element.addEventListener("click", (event) => {
      event.preventDefault();
      event.stopPropagation();
      onClick(event);
    });
  }
  for (const [key, value] of Object.entries(props.attrs ?? {})) {
    element.setAttribute(key, value);
  }
  for (const child of children) {
    if (child !== false && child !== null && child !== undefined) {
      element.append(child);
    }
  }
  return element;
}

export function icon(name: string, extra = ""): HTMLElement {
  return h("span", { class: `codicon codicon-${name} ${extra}`.trim() });
}

export interface ButtonOptions {
  readonly primary?: boolean;
  readonly title?: string;
  readonly disabled?: boolean;
  readonly class?: string;
}

export function button(
  label: string,
  iconName: string | undefined,
  onClick: () => void,
  options: ButtonOptions = {},
): HTMLButtonElement {
  const classes = ["button", options.primary ? "primary" : "secondary", options.class ?? ""];
  const element = h(
    "button",
    {
      class: classes.join(" ").trim(),
      onClick,
      ...(options.title ? { title: options.title } : {}),
    },
    iconName ? icon(iconName) : null,
    h("span", {}, label),
  );
  element.disabled = options.disabled ?? false;
  return element;
}

export function iconButton(
  iconName: string,
  title: string,
  onClick: () => void,
  disabled = false,
): HTMLButtonElement {
  const element = h(
    "button",
    { class: "icon-button", title, onClick, attrs: { "aria-label": title } },
    icon(iconName),
  );
  element.disabled = disabled;
  return element;
}

export function run(command: string, arg?: unknown): void {
  api.postMessage(
    arg === undefined ? { type: "command", command } : { type: "command", command, arg },
  );
}

export function send(message: FromWebview): void {
  api.postMessage(message);
}

export function saved<T>(key: string, fallback: T): T {
  const state = api.getState();
  if (typeof state === "object" && state !== null && key in state) {
    return (state as Record<string, T>)[key] ?? fallback;
  }
  return fallback;
}

export function save(key: string, value: unknown): void {
  const state = api.getState();
  const current = typeof state === "object" && state !== null ? state : {};
  api.setState({ ...current, [key]: value });
}

export function listen(handler: (message: ToWebview) => void): void {
  window.addEventListener("message", (event: MessageEvent<ToWebview>) => {
    handler(event.data);
  });
  send({ type: "ready" });
}

export function mount(content: Node[]): void {
  const root = document.getElementById("root");
  root?.replaceChildren(...content);
}

export function bytes(size: number): string {
  if (size < KIB) {
    return `${String(size)} B`;
  }
  if (size < MIB) {
    return `${(size / KIB).toFixed(1)} KiB`;
  }
  return `${(size / MIB).toFixed(2)} MiB`;
}

export function ago(time: number): string {
  const elapsed = Date.now() - time;
  if (elapsed < MINUTE) {
    return "just now";
  }
  if (elapsed < HOUR) {
    return `${String(Math.floor(elapsed / MINUTE))} min ago`;
  }
  if (elapsed < DAY) {
    return `${String(Math.floor(elapsed / HOUR))} h ago`;
  }
  return new Date(time).toLocaleDateString();
}

export function section(
  id: string,
  title: string,
  badge: string | undefined,
  actions: Node[],
  ...content: Child[]
): HTMLElement {
  const open = saved<Record<string, boolean>>("sections", {})[id] ?? true;
  const details = h(
    "details",
    { class: "section" },
    h(
      "summary",
      {},
      icon("chevron-right", "chevron"),
      h("span", { class: "section-title" }, title),
      badge ? h("span", { class: "badge" }, badge) : null,
      h("span", { class: "section-actions" }, ...actions),
    ),
    h("div", { class: "section-body" }, ...content),
  );
  details.open = open;
  details.addEventListener("toggle", () => {
    const sections = saved<Record<string, boolean>>("sections", {});
    save("sections", { ...sections, [id]: details.open });
  });
  return details;
}
