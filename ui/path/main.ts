import { DEFAULT_FIELD } from "../fields";
import { startApp } from "../shared/app";
import { h } from "../shared/dom";
import { FieldView } from "../shared/field/view";
import { DEFAULT_UNITS, formatLength } from "../shared/units";

const { body } = startApp({ title: "Bromine Path", icon: "milestone" });
const field = new FieldView(DEFAULT_FIELD);
const position = h("span", { class: "muted" });
body.append(field.element, h("div", { class: "app-status" }, position));

field.element.addEventListener("pointermove", (event) => {
  const point = field.toField(event.offsetX, event.offsetY);
  position.textContent = `${formatLength(point.x, DEFAULT_UNITS.length)}, ${formatLength(point.y, DEFAULT_UNITS.length)}`;
});
field.element.addEventListener("pointerleave", () => {
  position.textContent = "";
});
