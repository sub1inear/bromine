import { DEFAULT_FIELD } from "../../fields";
import type { Pose } from "../../shared/field/description";
import { drawRobot, ROBOT_SIZE } from "../../shared/field/robot";
import { FieldView, type FieldLayer } from "../../shared/field/view";
import { h, iconButton } from "../../shared/dom";
import { themeColor } from "../../shared/theme";
import { toRadians } from "../../shared/units";
import { lastAtOrBefore } from "../data";
import { formatValue, seriesColor } from "../format";
import { drawStops, PLAIN_STYLE } from "../../path/draw";
import { stopsOf } from "../../path/route";
import type { RouteKey, Segment, Topic, TopicKind } from "../model";
import { isRecord, readNumber, readStrings } from "../read";
import type { ScopeView, ViewContext, ViewSettings } from "../views";

interface FieldSettings {
  readonly hidden: readonly string[];
  readonly ghosts: readonly string[];
  readonly trail: number;
  readonly route: RouteKey | null;
}

const NO_ROUTE = "";
const NO_ROUTE_TEXT = "No route";
const ROUTE_VALUE_SEPARATOR = "\n";

function readRoute(value: unknown): RouteKey | null {
  if (!isRecord(value) || typeof value.file !== "string" || typeof value.name !== "string") {
    return null;
  }
  return { file: value.file, name: value.name };
}

function routeValue(route: RouteKey): string {
  return `${route.file}${ROUTE_VALUE_SEPARATOR}${route.name}`;
}

const FIELD_KINDS: readonly TopicKind[] = ["pose", "poses", "segments"];
const DEFAULT_TRAIL = 5;
const MAX_TRAIL = 600;
const TRAIL_PX = 2;
const TRAIL_ALPHA = 0.6;
const PARTICLE_PX = 4;
const PARTICLE_ALPHA = 0.5;
const RAY_PX = 1.5;
const RAY_END_PX = 3;
const EMPTY_TEXT = "No pose, particle or ray topics yet";
const ROUTE_ALPHA = 0.7;

function readSettings(value: unknown): FieldSettings {
  const stored = isRecord(value) ? value : {};
  return {
    hidden: readStrings(stored.hidden),
    ghosts: readStrings(stored.ghosts),
    trail: readNumber(stored.trail, DEFAULT_TRAIL, 0, MAX_TRAIL),
    route: readRoute(stored.route),
  };
}

function isPose(value: unknown): value is Pose {
  return (
    isRecord(value) &&
    typeof value.x === "number" &&
    typeof value.y === "number" &&
    typeof value.heading === "number"
  );
}

export class FieldScopeView implements ScopeView {
  readonly element: HTMLElement;
  private readonly field = new FieldView(DEFAULT_FIELD);
  private readonly legend = h("div", { class: "scope-legend" });
  private readonly trailInput = h("input", {
    class: "input scope-number-input",
    attrs: {
      type: "number",
      min: "0",
      max: String(MAX_TRAIL),
      step: "1",
      "aria-label": "Trail length in seconds",
      title: "Trail length in seconds",
    },
  });
  private readonly routeSelect = h("select", {
    class: "dropdown",
    attrs: { "aria-label": "Route to overlay", title: "Route to overlay" },
  });
  private readonly routeError = h("span", { class: "error scope-route-error" });
  private readonly owner = crypto.randomUUID();
  private readonly values = new Map<string, HTMLElement>();
  private settings: FieldSettings;
  private version = -1;
  private readonly cleanup: (() => void)[] = [];

  constructor(
    private readonly context: ViewContext,
    private readonly stored: ViewSettings,
  ) {
    this.settings = readSettings(stored.value);
    this.trailInput.value = String(this.settings.trail);
    this.trailInput.addEventListener("change", () => {
      const trail = readNumber(Number(this.trailInput.value), this.settings.trail, 0, MAX_TRAIL);
      this.trailInput.value = String(trail);
      this.store({ ...this.settings, trail });
    });
    this.routeSelect.addEventListener("change", () => {
      const route =
        this.context.routes.routes.find((entry) => routeValue(entry) === this.routeSelect.value) ??
        null;
      this.store({
        ...this.settings,
        route: route ? { file: route.file, name: route.name } : null,
      });
      this.context.routes.want(this.owner, this.settings.route);
    });
    this.element = h(
      "div",
      { class: "scope-view" },
      h(
        "div",
        { class: "scope-view-toolbar" },
        this.routeSelect,
        this.routeError,
        h("label", { class: "muted" }, "Trail (s)"),
        this.trailInput,
        this.legend,
      ),
      this.field.element,
    );
    const layer: FieldLayer = (canvas, view) => {
      this.draw(canvas, view);
    };
    this.cleanup.push(
      this.field.addLayer(layer),
      context.data.onChange(() => {
        this.refresh();
      }),
      context.cursor.onChange(() => {
        this.refresh();
      }),
      context.routes.onChange(() => {
        this.renderRoutes();
        this.field.redraw();
      }),
    );
    context.routes.want(this.owner, this.settings.route);
    this.renderRoutes();
    this.refresh();
  }

  dispose(): void {
    this.context.routes.want(this.owner, null);
    for (const dispose of this.cleanup.splice(0)) {
      dispose();
    }
    this.field.dispose();
  }

  private renderRoutes(): void {
    const current = this.settings.route;
    const entries = this.context.routes.routes;
    const options = entries.map((entry) =>
      h("option", { attrs: { value: routeValue(entry) } }, `${entry.name} (${entry.label})`),
    );
    if (current && !entries.some((entry) => routeValue(entry) === routeValue(current))) {
      options.unshift(h("option", { attrs: { value: routeValue(current) } }, current.name));
    }
    this.routeSelect.replaceChildren(
      h("option", { attrs: { value: NO_ROUTE } }, NO_ROUTE_TEXT),
      ...options,
    );
    this.routeSelect.value = current ? routeValue(current) : NO_ROUTE;
    this.routeSelect.disabled = entries.length === 0 && !current;
    const overlay = current ? this.context.routes.overlay(current) : undefined;
    this.routeError.textContent = overlay?.error ?? "";
    this.routeError.title = overlay?.error ?? "";
  }

  private drawRoute(canvas: CanvasRenderingContext2D, view: FieldView): void {
    const route = this.settings.route;
    const overlay = route ? this.context.routes.overlay(route) : undefined;
    if (!overlay?.route) {
      return;
    }
    canvas.save();
    canvas.globalAlpha = ROUTE_ALPHA;
    drawStops(canvas, view, stopsOf(overlay.route), PLAIN_STYLE);
    canvas.restore();
  }

  private store(settings: FieldSettings): void {
    this.settings = settings;
    this.stored.save(settings);
    this.renderLegend();
    this.field.redraw();
  }

  private fieldTopics(): Topic[] {
    return this.context.data.topics
      .filter((topic) => FIELD_KINDS.includes(topic.kind))
      .sort((a, b) => a.name.localeCompare(b.name));
  }

  private refresh(): void {
    if (this.version !== this.context.data.topicsVersion) {
      this.version = this.context.data.topicsVersion;
      this.renderLegend();
    }
    for (const [name, element] of this.values) {
      const topic = this.context.data.topic(name);
      const sample = this.context.data.sampleAt(name, this.context.cursor.time);
      element.textContent = topic && sample ? formatValue(topic, sample.value) : "";
    }
    this.field.redraw();
  }

  private toggle(list: readonly string[], name: string): string[] {
    return list.includes(name) ? list.filter((each) => each !== name) : [...list, name];
  }

  private renderLegend(): void {
    this.values.clear();
    const topics = this.fieldTopics();
    const chips = topics.map((topic, index) => {
      const hidden = this.settings.hidden.includes(topic.name);
      const ghost = this.settings.ghosts.includes(topic.name);
      const swatch = h("span", { class: "scope-swatch" });
      swatch.style.background = `var(--vscode-${seriesColor(index)})`;
      const value = h("span", { class: "muted" });
      this.values.set(topic.name, value);
      return h(
        "span",
        { class: hidden ? "scope-chip off" : "scope-chip" },
        swatch,
        h("span", {}, topic.name),
        value,
        topic.kind === "pose"
          ? iconButton(
              ghost ? "circle-large-outline" : "circle-large-filled",
              ghost
                ? "Drawn as an outline. Draw as a robot"
                : "Drawn as a robot. Draw as an outline",
              () => {
                this.store({
                  ...this.settings,
                  ghosts: this.toggle(this.settings.ghosts, topic.name),
                });
              },
            )
          : null,
        iconButton(
          hidden ? "eye-closed" : "eye",
          hidden ? `Show ${topic.name}` : `Hide ${topic.name}`,
          () => {
            this.store({ ...this.settings, hidden: this.toggle(this.settings.hidden, topic.name) });
          },
        ),
      );
    });
    this.legend.replaceChildren(
      ...(chips.length > 0 ? chips : [h("span", { class: "muted" }, EMPTY_TEXT)]),
    );
  }

  private draw(canvas: CanvasRenderingContext2D, view: FieldView): void {
    const time = this.context.cursor.time;
    const topics = this.fieldTopics();
    this.drawRoute(canvas, view);
    const order: TopicKind[] = ["segments", "poses", "pose"];
    for (const kind of order) {
      topics.forEach((topic, index) => {
        if (topic.kind !== kind || this.settings.hidden.includes(topic.name)) {
          return;
        }
        const color = seriesColor(index);
        const sample = this.context.data.sampleAt(topic.name, time);
        if (!sample) {
          return;
        }
        canvas.save();
        if (kind === "segments" && Array.isArray(sample.value)) {
          this.drawRays(canvas, view, sample.value as readonly Segment[], color);
        } else if (kind === "poses" && Array.isArray(sample.value)) {
          this.drawParticles(canvas, view, sample.value as readonly Pose[], color);
        } else if (kind === "pose" && isPose(sample.value)) {
          this.drawTrail(canvas, view, topic.name, sample.time, color);
          drawRobot(
            canvas,
            view,
            sample.value,
            ROBOT_SIZE,
            color,
            this.settings.ghosts.includes(topic.name),
          );
        }
        canvas.restore();
      });
    }
  }

  private drawTrail(
    canvas: CanvasRenderingContext2D,
    view: FieldView,
    name: string,
    time: number,
    color: string,
  ): void {
    const column = this.context.data.column(name);
    if (!column || this.settings.trail <= 0) {
      return;
    }
    const first = Math.max(lastAtOrBefore(column.times, time - this.settings.trail), 0);
    const last = lastAtOrBefore(column.times, time);
    canvas.strokeStyle = themeColor(color);
    canvas.globalAlpha = TRAIL_ALPHA;
    canvas.lineWidth = view.pixels(TRAIL_PX);
    canvas.lineJoin = "round";
    canvas.beginPath();
    for (let index = first; index <= last; index++) {
      const pose = column.values[index];
      if (isPose(pose)) {
        canvas.lineTo(pose.x, pose.y);
      }
    }
    canvas.stroke();
  }

  private drawParticles(
    canvas: CanvasRenderingContext2D,
    view: FieldView,
    poses: readonly Pose[],
    color: string,
  ): void {
    const length = view.pixels(PARTICLE_PX);
    canvas.strokeStyle = themeColor(color);
    canvas.globalAlpha = PARTICLE_ALPHA;
    canvas.lineWidth = view.pixels(1);
    canvas.beginPath();
    for (const pose of poses) {
      if (!isPose(pose)) {
        continue;
      }
      const angle = toRadians(pose.heading);
      canvas.moveTo(pose.x, pose.y);
      canvas.lineTo(pose.x + Math.sin(angle) * length, pose.y + Math.cos(angle) * length);
    }
    canvas.stroke();
  }

  private drawRays(
    canvas: CanvasRenderingContext2D,
    view: FieldView,
    segments: readonly Segment[],
    color: string,
  ): void {
    const end = view.pixels(RAY_END_PX);
    canvas.strokeStyle = themeColor(color);
    canvas.fillStyle = themeColor(color);
    canvas.lineWidth = view.pixels(RAY_PX);
    canvas.beginPath();
    for (const segment of segments) {
      canvas.moveTo(segment.start.x, segment.start.y);
      canvas.lineTo(segment.end.x, segment.end.y);
    }
    canvas.stroke();
    for (const segment of segments) {
      canvas.beginPath();
      canvas.arc(segment.end.x, segment.end.y, end, 0, Math.PI * 2);
      canvas.fill();
    }
  }
}
