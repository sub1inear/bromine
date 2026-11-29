import { drawRobot } from "../shared/field/robot";
import type { FieldView } from "../shared/field/view";
import { h, iconButton } from "../shared/dom";
import { frameAt, type Timeline, timelineOf } from "./preview";
import type { Route } from "./protocol";
import { ROBOT_SIZE } from "./robot";

const MILLISECONDS_PER_SECOND = 1000;
const TIME_DIGITS = 1;
const SCRUB_STEP_S = 0.01;
const PREVIEW_COLOR = "charts-blue";
const PLAY_ICON = "play";
const PAUSE_ICON = "debug-pause";

function seconds(value: number): string {
  return `${value.toFixed(TIME_DIGITS)} s`;
}

export class RoutePlayer {
  readonly element: HTMLElement;
  private timeline: Timeline | null = null;
  private time = 0;
  private active = false;
  private frame: number | undefined;
  private last: number | undefined;
  private readonly playButton: HTMLButtonElement;
  private readonly stopButton: HTMLButtonElement;
  private readonly scrubber: HTMLInputElement;
  private readonly clock = h("span", { class: "player-clock" });
  private readonly note = h("span", { class: "muted player-note" });

  constructor(private readonly view: FieldView) {
    this.playButton = iconButton(PLAY_ICON, "Play the route", () => {
      this.toggle();
    });
    this.stopButton = iconButton("debug-stop", "Stop the preview", () => {
      this.stop();
    });
    this.scrubber = h("input", {
      class: "player-scrubber",
      attrs: { type: "range", min: "0", step: String(SCRUB_STEP_S), "aria-label": "Preview time" },
    });
    this.scrubber.addEventListener("input", () => {
      this.time = Number(this.scrubber.value);
      this.active = true;
      this.pause();
    });
    this.element = h(
      "div",
      { class: "path-toolbar player" },
      this.playButton,
      this.stopButton,
      this.scrubber,
      this.clock,
      this.note,
    );
    view.addLayer((context) => {
      const frame = this.active && this.timeline ? frameAt(this.timeline, this.time) : undefined;
      if (frame) {
        drawRobot(context, view, frame.pose, ROBOT_SIZE, PREVIEW_COLOR);
      }
    });
    this.setRoute(null);
  }

  setRoute(route: Route | null): void {
    this.timeline = route ? timelineOf(route) : null;
    const duration = this.timeline?.duration ?? 0;
    this.time = Math.min(this.time, duration);
    this.scrubber.max = String(duration);
    const empty = !this.timeline || this.timeline.phases.length === 0;
    this.playButton.disabled = empty;
    this.scrubber.disabled = empty;
    if (empty) {
      this.stop();
    }
    const skipped = this.timeline?.skipped ?? 0;
    this.note.textContent =
      skipped > 0 ? `${String(skipped)} ${skipped === 1 ? "motion" : "motions"} not timed` : "";
    this.show();
  }

  private toggle(): void {
    if (this.frame !== undefined) {
      this.pause();
      return;
    }
    const duration = this.timeline?.duration ?? 0;
    if (this.time >= duration) {
      this.time = 0;
    }
    this.active = true;
    this.last = undefined;
    this.frame = requestAnimationFrame((now) => {
      this.tick(now);
    });
    this.show();
  }

  private tick(now: number): void {
    const duration = this.timeline?.duration ?? 0;
    if (this.last !== undefined) {
      this.time = Math.min(this.time + (now - this.last) / MILLISECONDS_PER_SECOND, duration);
    }
    this.last = now;
    if (this.time >= duration) {
      this.frame = undefined;
    } else {
      this.frame = requestAnimationFrame((next) => {
        this.tick(next);
      });
    }
    this.show();
  }

  private pause(): void {
    if (this.frame !== undefined) {
      cancelAnimationFrame(this.frame);
      this.frame = undefined;
    }
    this.show();
  }

  private stop(): void {
    this.pause();
    this.active = false;
    this.time = 0;
    this.show();
  }

  private show(): void {
    const playing = this.frame !== undefined;
    const playIcon = this.playButton.firstElementChild;
    if (playIcon) {
      playIcon.className = `codicon codicon-${playing ? PAUSE_ICON : PLAY_ICON}`;
    }
    const label = playing ? "Pause the preview" : "Play the route";
    this.playButton.title = label;
    this.playButton.setAttribute("aria-label", label);
    this.stopButton.disabled = !this.active;
    this.scrubber.value = String(this.time);
    const duration = this.timeline?.duration ?? 0;
    this.clock.textContent = this.active
      ? `${seconds(this.time)} / ${seconds(duration)}`
      : seconds(duration);
    this.view.redraw();
  }
}
