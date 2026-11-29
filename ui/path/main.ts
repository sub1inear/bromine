import { DEFAULT_FIELD } from "../fields";
import { startApp } from "../shared/app";
import { h, iconButton } from "../shared/dom";
import { FieldView } from "../shared/field/view";
import { DEFAULT_UNITS, formatLength } from "../shared/units";
import { RouteCanvas } from "./canvas";
import { ExportPanel } from "./export";
import { SegmentList } from "./list";
import { RoutePicker } from "./picker";
import { RoutePlayer } from "./player";
import type { Edit, FromPath, Route, ScratchState, ToPath } from "./protocol";
import { segmentsOf } from "./route";
import { HostScratch } from "./scratch";
import { siteToolbar } from "./site";

const EMPTY_TEXT = "Pick a route or create one";
const DELETE_KEYS = new Set(["Delete", "Backspace"]);
const ESCAPE_KEY = "Escape";
const EDITABLE_TAGS = new Set(["INPUT", "TEXTAREA", "SELECT"]);
const UNDO_KEY = "z";
const REDO_KEY = "y";
const DISCONNECTED_TEXT = "Disconnected from the host";
const EXPORT_TARGET_KEY = "exportTarget";
const IMPORT_FILE_TYPES = ".txt";

const { body, host } = startApp({ app: "path", title: "Bromine Path" });
const field = new FieldView(DEFAULT_FIELD);
const title = h("span");
const routeFile = h("span", { class: "muted" });
const PATH_SEPARATORS = /[\\/]/;
const problem = h("span", { class: "error" });
const position = h("span", { class: "muted" });

let route: Route | null = null;
let selected: number | null = null;

function send(edit: Edit): void {
  post({ type: "edit", edit });
}

function select(segment: number | null): void {
  selected = segment;
  canvas.setSelected(segment);
  list.setSelected(segment);
}

function post(message: FromPath): void {
  host.send(message);
}

const events = { select, edit: send };
const canvas = new RouteCanvas(field, DEFAULT_FIELD, events);
const list = new SegmentList(events);
const player = new RoutePlayer(field);
const picker = new RoutePicker({
  open: (file, name) => {
    post({ type: "open", file, name });
  },
  create: (file, name) => {
    post({ type: "create", file, name });
  },
});

let hasHistory = false;
const undoButton = iconButton("discard", "Undo", () => {
  post({ type: "undo" });
});
const redoButton = iconButton("redo", "Redo", () => {
  post({ type: "redo" });
});
for (const historyButton of [undoButton, redoButton]) {
  historyButton.disabled = true;
  historyButton.classList.add("hidden");
}
const savedTarget = host.loadState(EXPORT_TARGET_KEY);
const exporter = new ExportPanel(
  {
    export: (to) => {
      post({ type: "export", to });
    },
    insert: (code) => {
      post({ type: "insert", code });
    },
    choose: (to) => {
      host.saveState(EXPORT_TARGET_KEY, to);
    },
  },
  typeof savedTarget === "string" ? savedTarget : null,
);
const importInput = h("input", {
  class: "hidden",
  attrs: { type: "file", accept: IMPORT_FILE_TYPES },
});
importInput.addEventListener("change", () => {
  const file = importInput.files?.[0];
  importInput.value = "";
  if (!file) {
    return;
  }
  file.text().then(
    (data) => {
      send({ type: "import", data });
    },
    (error: unknown) => {
      problem.textContent = `Cannot read ${file.name}: ${String(error)}`;
    },
  );
});
const importButton = iconButton("folder-opened", "Import a path.jerryio file", () => {
  importInput.click();
});
importButton.disabled = true;
picker.toolbar.append(importButton, importInput, exporter.toggle, undoButton, redoButton);
const scratch = new HostScratch(post);
const notice = h("span", { class: "muted" });
const codeTools = siteToolbar(host.site ?? scratch, (text) => {
  notice.textContent = text;
});
const scratchTools = [h("span", { class: "scope-pane-spacer" }), notice, ...codeTools.elements];
picker.toolbar.append(...scratchTools);
picker.element.append(exporter.element);
showCodeTools(host.site !== null);

function showCodeTools(shown: boolean): void {
  for (const element of scratchTools) {
    element.classList.toggle("hidden", !shown);
  }
}

function setHistory(canUndo: boolean, canRedo: boolean): void {
  hasHistory = true;
  undoButton.disabled = !canUndo;
  redoButton.disabled = !canRedo;
  undoButton.classList.remove("hidden");
  redoButton.classList.remove("hidden");
}

function clearHistory(): void {
  hasHistory = false;
  for (const historyButton of [undoButton, redoButton]) {
    historyButton.disabled = true;
    historyButton.classList.add("hidden");
  }
}

function setScratch(state: ScratchState | null): void {
  if (host.site) {
    return;
  }
  scratch.set(state);
  codeTools.update();
  showCodeTools(scratch.open);
  if (!scratch.open) {
    clearHistory();
  }
}

body.append(
  picker.element,
  h(
    "div",
    { class: "app-split" },
    h("div", { class: "path-field" }, field.element, player.element),
    list.element,
  ),
  h("div", { class: "app-status" }, title, routeFile, problem, position),
);

function receive(message: ToPath): void {
  switch (message.type) {
    case "routes": {
      picker.setRoutes(message.routes, message.files);
      exporter.setTargets(message.exports);
      const [first] = message.routes;
      const open = message.routes.some(
        (entry) => entry.name === route?.name && entry.file === route.file,
      );
      if (host.site && first && !open) {
        post({ type: "open", file: first.file, name: first.name });
      }
      return;
    }
    case "exported":
      exporter.show(message);
      return;
    case "history":
      setHistory(message.canUndo, message.canRedo);
      return;
    case "scratch":
      setScratch(message.scratch);
      return;
    case "error":
      problem.textContent = message.message;
      return;
    case "route":
      break;
  }
  picker.setCurrent(message.file, message.name);
  if (message.route || message.name !== route?.name || message.file !== route.file) {
    route = message.route;
    const count = route ? segmentsOf(route).length : 0;
    if (selected !== null && selected >= count) {
      selected = null;
    }
    canvas.setRoute(route);
    list.setRoute(route);
    player.setRoute(route);
    importButton.disabled = route === null;
    select(selected);
    exporter.refresh();
  }
  const file = message.file.split(PATH_SEPARATORS).pop() ?? message.file;
  const line = route ? `:${String(route.range.line)}` : "";
  title.textContent = message.name;
  routeFile.textContent = `${file}${line}`;
  routeFile.title = message.file;
  problem.textContent = message.error ?? "";
}

title.textContent = EMPTY_TEXT;
host.onMessage((message) => {
  receive(message as ToPath);
});
host.onStatus((status) => {
  if (status === "closed") {
    problem.textContent = DISCONNECTED_TEXT;
  }
});

function historyStep(event: KeyboardEvent): FromPath | null {
  if (!hasHistory || !(event.ctrlKey || event.metaKey) || event.altKey) {
    return null;
  }
  const key = event.key.toLowerCase();
  if (key === UNDO_KEY) {
    return { type: event.shiftKey ? "redo" : "undo" };
  }
  return key === REDO_KEY && !event.shiftKey ? { type: "redo" } : null;
}

window.addEventListener("keydown", (event) => {
  if (event.target instanceof HTMLElement && EDITABLE_TAGS.has(event.target.tagName)) {
    return;
  }
  const step = historyStep(event);
  if (step) {
    event.preventDefault();
    post(step);
    return;
  }
  if (event.key === ESCAPE_KEY) {
    select(null);
  } else if (DELETE_KEYS.has(event.key) && selected !== null && route) {
    const segment = segmentsOf(route)[selected];
    if (segment?.editable) {
      send({ type: "delete", segment: selected });
      select(null);
    }
  }
});

field.element.addEventListener("pointermove", (event) => {
  const point = field.toField(event.offsetX, event.offsetY);
  position.textContent = `${formatLength(point.x, DEFAULT_UNITS.length)}, ${formatLength(point.y, DEFAULT_UNITS.length)}`;
});
field.element.addEventListener("pointerleave", () => {
  position.textContent = "";
});
