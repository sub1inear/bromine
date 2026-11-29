import { h, icon, iconButton } from "../shared/dom";
import { DEFAULT_UNITS, formatAngle, formatLength } from "../shared/units";
import type { Edit, MotionKind, Route, Segment, Target } from "./protocol";

export interface SegmentListEvents {
  readonly select: (segment: number | null) => void;
  readonly edit: (edit: Edit) => void;
}

const KIND_ICONS: Readonly<Record<MotionKind, string>> = {
  setPose: "location",
  moveToPoint: "arrow-right",
  moveToPose: "arrow-right",
  turnToAngle: "refresh",
  turnToPoint: "refresh",
  turnBy: "refresh",
  swingToAngle: "redo",
  swingToPoint: "redo",
  swingBy: "redo",
  driveBy: "arrow-up",
};

const LENGTH_STEP = "0.1";
const ANGLE_STEP = "1";
const LENGTH_LABEL = "in";
const ANGLE_LABEL = "deg";

function describe(target: Target | null): string {
  const units = DEFAULT_UNITS;
  switch (target?.type) {
    case "point":
      return `${formatLength(target.x.inches, units.length)}, ${formatLength(target.y.inches, units.length)}`;
    case "pose":
      return `${formatLength(target.x.inches, units.length)}, ${formatLength(target.y.inches, units.length)}, ${formatAngle(target.heading.degrees, units.angle)}`;
    case "angle":
      return formatAngle(target.angle.degrees, units.angle);
    case "distance":
      return formatLength(target.distance.inches, units.length);
    case undefined:
      return "computed";
  }
}

function headingOf(target: Target | null): number | undefined {
  switch (target?.type) {
    case "pose":
      return target.heading.degrees;
    case "angle":
      return target.angle.degrees;
    default:
      return undefined;
  }
}

function firstLine(text: string): string {
  return text.split("\n", 1)[0]?.trim() ?? "";
}

export class SegmentList {
  readonly element: HTMLElement;
  private readonly rows: HTMLElement;
  private readonly detail: HTMLElement;
  private route: Route | null = null;
  private selected: number | null = null;

  constructor(private readonly events: SegmentListEvents) {
    this.rows = h("div", { class: "segment-rows" });
    this.detail = h("div", { class: "segment-detail" });
    this.element = h(
      "aside",
      { class: "side-panel" },
      h("div", { class: "panel-title" }, "Segments"),
      this.rows,
      this.detail,
    );
  }

  setRoute(route: Route | null): void {
    this.route = route;
    this.render();
  }

  setSelected(segment: number | null): void {
    this.selected = segment;
    this.render();
  }

  private render(): void {
    this.rows.replaceChildren();
    this.detail.replaceChildren();
    if (!this.route) {
      return;
    }
    let index = 0;
    let chosen: Segment | undefined;
    for (const item of this.route.items) {
      if (item.type === "marker") {
        this.rows.append(h("div", { class: "segment-row marker muted" }, firstLine(item.text)));
        continue;
      }
      const segment = index++;
      if (segment === this.selected) {
        chosen = item;
      }
      this.rows.append(this.row(item, segment));
    }
    if (chosen && this.selected !== null) {
      this.detail.append(...this.details(chosen, this.selected));
    }
  }

  private row(segment: Segment, index: number): HTMLElement {
    const classes = ["segment-row", index === this.selected ? "selected" : ""];
    return h(
      "div",
      {
        class: classes.join(" ").trim(),
        title: segment.editable ? segment.function : `${segment.function} (read-only)`,
        onClick: () => {
          this.events.select(index === this.selected ? null : index);
        },
      },
      icon(KIND_ICONS[segment.kind]),
      h("span", { class: "segment-name" }, segment.function),
      h("span", { class: "segment-value muted" }, describe(segment.target)),
      segment.asynchronous ? h("span", { class: "muted" }, "async") : null,
      segment.editable ? null : icon("lock", "muted"),
    );
  }

  private details(segment: Segment, index: number): HTMLElement[] {
    const target = segment.target;
    const fields: HTMLElement[] = [];
    if (target?.type === "point" || target?.type === "pose") {
      const x = target.x.inches;
      const y = target.y.inches;
      fields.push(
        this.number("X", LENGTH_LABEL, x, LENGTH_STEP, segment.editable, (value) => {
          this.events.edit({ type: "moveWaypoint", segment: index, x: value, y });
        }),
        this.number("Y", LENGTH_LABEL, y, LENGTH_STEP, segment.editable, (value) => {
          this.events.edit({ type: "moveWaypoint", segment: index, x, y: value });
        }),
      );
    }
    if (target?.type === "distance") {
      fields.push(
        this.number(
          "Distance",
          LENGTH_LABEL,
          target.distance.inches,
          LENGTH_STEP,
          segment.editable,
          (value) => {
            this.events.edit({ type: "setDistance", segment: index, distance: value });
          },
        ),
      );
    }
    const heading = headingOf(target);
    if (heading !== undefined) {
      fields.push(
        this.number("Heading", ANGLE_LABEL, heading, ANGLE_STEP, segment.editable, (value) => {
          this.events.edit({ type: "setHeading", segment: index, heading: value });
        }),
      );
    }
    const header = h(
      "div",
      { class: "detail-header" },
      h("span", { class: "segment-name" }, segment.function),
      iconButton(
        "trash",
        "Delete segment",
        () => {
          this.events.edit({ type: "delete", segment: index });
          this.events.select(null);
        },
        !segment.editable,
      ),
    );
    const settings = segment.settings
      ? h("pre", { class: "segment-settings muted" }, segment.settings)
      : null;
    const note = segment.editable
      ? null
      : h("div", { class: "muted" }, "Read-only: the arguments are computed in code");
    return [header, ...fields, ...(settings ? [settings] : []), ...(note ? [note] : [])];
  }

  private number(
    label: string,
    unit: string,
    value: number,
    step: string,
    enabled: boolean,
    onChange: (value: number) => void,
  ): HTMLElement {
    const input = h("input", {
      class: "input",
      attrs: { type: "number", step, value: String(value) },
    });
    input.disabled = !enabled;
    input.addEventListener("change", () => {
      const parsed = Number(input.value);
      if (input.value.trim() !== "" && Number.isFinite(parsed)) {
        onChange(parsed);
      }
    });
    return h(
      "label",
      { class: "detail-field" },
      h("span", {}, label),
      input,
      h("span", { class: "muted" }, unit),
    );
  }
}
