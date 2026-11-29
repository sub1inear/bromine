import { startApp } from "../shared/app";
import { h, iconButton } from "../shared/dom";
import { RangeSelection, TimeCursor } from "./cursor";
import { ScopeData } from "./data";
import { formatTime } from "./format";
import { defaultLayout, type Layout, readLayout, readLayouts } from "./layout";
import type { Source, SourceKind, StopReason, ToScope, ToScopeHost } from "./model";
import { RouteOverlays } from "./routes";
import { ScopeShell } from "./shell";
import { createStop, stopButton, watchWindow } from "./stop";

const LAYOUT_KEY = "layout";
const LAYOUTS_KEY = "layouts";
const NO_LAYOUT = "";
const SAVED_PLACEHOLDER = "Saved layouts";
const LIVE_TEXT = "Cursor: live";
const DISCONNECTED_TEXT = "Disconnected from the host";
const NO_SOURCE_TEXT = "No source";
const STOP_SHOWN_MS = 2000;
const STOP_NOT_SENT_TEXT = "Stop not sent: not connected";
const STOP_TEXT: Readonly<Record<StopReason, string>> = {
  button: "Stop sent",
  escape: "Stop sent (Escape)",
  space: "Stop sent (Space)",
  blur: "Stop sent (focus left Scope)",
  hidden: "Stop sent (Scope hidden)",
  close: "Stop sent (Scope closed)",
};
const SOURCE_LABELS: Readonly<Record<SourceKind, string>> = {
  usb: "USB",
  radio: "Controller radio",
  sim: "Simulator",
  log: "Log file",
};

const { body, host } = startApp({ app: "scope", title: "Bromine Scope" });
const cursor = new TimeCursor();
const selection = new RangeSelection();
const data = new ScopeData();
const routes = new RouteOverlays(host);
const saved = readLayouts(host.loadState(LAYOUTS_KEY));

const shell = new ScopeShell(
  { host, cursor, selection, data, routes },
  readLayout(host.loadState(LAYOUT_KEY)) ?? defaultLayout(),
  (layout) => {
    host.saveState(LAYOUT_KEY, layout);
  },
  (target) => {
    watchWindow(target, stop);
  },
);

const select = h("select", { class: "dropdown", title: "Saved layouts" });
const name = h("input", {
  class: "input",
  attrs: { placeholder: "Layout name", "aria-label": "Layout name" },
});
const saveButton = iconButton("save", "Save the layout under this name", () => {
  const chosen = name.value.trim();
  if (chosen === "") {
    return;
  }
  saved.set(chosen, shell.layout);
  storeLayouts();
  fillLayouts(chosen);
});
const deleteButton = iconButton("trash", "Delete the saved layout", () => {
  if (select.value === NO_LAYOUT) {
    return;
  }
  saved.delete(select.value);
  storeLayouts();
  fillLayouts(NO_LAYOUT);
});

function storeLayouts(): void {
  host.saveState(LAYOUTS_KEY, Object.fromEntries(saved));
}

function fillLayouts(current: string): void {
  const placeholder = h("option", { attrs: { value: NO_LAYOUT } }, SAVED_PLACEHOLDER);
  const options = [...saved.keys()]
    .sort((a, b) => a.localeCompare(b))
    .map((layoutName) => h("option", { attrs: { value: layoutName } }, layoutName));
  select.replaceChildren(placeholder, ...options);
  select.value = saved.has(current) ? current : NO_LAYOUT;
  deleteButton.disabled = select.value === NO_LAYOUT;
  refreshSave();
}

function refreshSave(): void {
  saveButton.disabled = name.value.trim() === "";
}

select.addEventListener("change", () => {
  const layout: Layout | undefined = saved.get(select.value);
  deleteButton.disabled = layout === undefined;
  if (layout) {
    name.value = select.value;
    shell.setLayout(layout);
  }
  refreshSave();
});
name.addEventListener("input", refreshSave);
fillLayouts(NO_LAYOUT);

const sourceText = h("span", {}, NO_SOURCE_TEXT);
const cursorText = h("span", { class: "muted" }, LIVE_TEXT);
const problem = h("span", { class: "error" });
const stopText = h("span", { class: "muted" });
let stopTimer: ReturnType<typeof setTimeout> | undefined;
const stop = createStop(host, (reason, sent) => {
  stopText.textContent = sent ? STOP_TEXT[reason] : STOP_NOT_SENT_TEXT;
  stopText.className = sent ? "muted" : "error";
  clearTimeout(stopTimer);
  stopTimer = setTimeout(() => {
    stopText.textContent = "";
  }, STOP_SHOWN_MS);
});
watchWindow(window, stop);
const stopControl = stopButton(stop);
cursor.onChange((time) => {
  cursorText.textContent = time === null ? LIVE_TEXT : `Cursor: ${formatTime(time)}`;
});

function describeSource(source: Source | null, live: boolean): string {
  if (!source) {
    return NO_SOURCE_TEXT;
  }
  const kind = SOURCE_LABELS[source.kind];
  return `${kind}: ${source.name}${live ? " (live)" : ""}`;
}

host.onMessage((message) => {
  const received = message as ToScope | ToScopeHost;
  switch (received.type) {
    case "routes":
    case "overlay":
      routes.receive(received);
      return;
    case "error":
      problem.textContent = received.message;
      return;
    case "session":
      cursor.set(null);
      selection.set(null);
      problem.textContent = "";
      sourceText.textContent = describeSource(received.source, received.live);
      routes.resend();
      break;
    default:
      break;
  }
  data.receive(received);
});
host.onStatus((status) => {
  problem.textContent = status === "closed" ? DISCONNECTED_TEXT : "";
});

body.append(
  h(
    "div",
    { class: "app-toolbars" },
    h(
      "div",
      { class: "app-toolbar" },
      select,
      name,
      saveButton,
      deleteButton,
      h("span", { class: "scope-pane-spacer" }),
      stopControl,
    ),
  ),
  shell.element,
  h("div", { class: "app-status" }, sourceText, cursorText, stopText, problem),
);
