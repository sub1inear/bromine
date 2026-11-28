import { DEFAULT_FIELD } from "../fields";
import { startApp } from "../shared/app";
import { h } from "../shared/dom";
import { FieldView } from "../shared/field/view";
import { DEFAULT_UNITS, formatLength } from "../shared/units";
import { RouteCanvas } from "./canvas";
import { SegmentList } from "./list";
import type { Edit, FromPath, Route, ToPath } from "./protocol";
import { segmentsOf } from "./route";

const EMPTY_TEXT = "Open a route from a C++ file to show it here";
const DELETE_KEYS = new Set(["Delete", "Backspace"]);
const ESCAPE_KEY = "Escape";
const EDITABLE_TAGS = new Set(["INPUT", "TEXTAREA", "SELECT"]);

const { body, host } = startApp({ title: "Bromine Path", icon: "milestone" });
const field = new FieldView(DEFAULT_FIELD);
const title = h("span");
const problem = h("span", { class: "error" });
const position = h("span", { class: "muted" });

let route: Route | null = null;
let selected: number | null = null;

function send(edit: Edit): void {
  const message: FromPath = { type: "edit", edit };
  host.send(message);
}

function select(segment: number | null): void {
  selected = segment;
  canvas.setSelected(segment);
  list.setSelected(segment);
}

const events = { select, edit: send };
const canvas = new RouteCanvas(field, DEFAULT_FIELD, events);
const list = new SegmentList(events);

body.append(
  h("div", { class: "app-split" }, field.element, list.element),
  h("div", { class: "app-status" }, title, problem, position),
);

function receive(message: ToPath): void {
  if (message.route || message.name !== route?.name) {
    route = message.route;
    const count = route ? segmentsOf(route).length : 0;
    if (selected !== null && selected >= count) {
      selected = null;
    }
    canvas.setRoute(route);
    list.setRoute(route);
    select(selected);
  }
  title.textContent = message.name;
  problem.textContent = message.error ?? "";
}

title.textContent = EMPTY_TEXT;
host.onMessage((message) => {
  receive(message as ToPath);
});

window.addEventListener("keydown", (event) => {
  if (event.target instanceof HTMLElement && EDITABLE_TAGS.has(event.target.tagName)) {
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
