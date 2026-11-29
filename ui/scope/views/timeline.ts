import { h } from "../../shared/dom";
import { themeColor } from "../../shared/theme";
import { EVENT_LANES, type EventLane, type TimelineEvent } from "../model";
import { TimePlot, type PlotFrame } from "../plot";
import type { ScopeView, ViewContext } from "../views";

interface PlacedEvent {
  readonly event: TimelineEvent;
  readonly row: number;
}

const LANE_LABELS: Readonly<Record<EventLane, string>> = {
  competition: "Competition",
  motion: "Motions",
  fault: "Faults",
};

const LANE_COLORS: Readonly<Record<EventLane, string>> = {
  competition: "charts-green",
  motion: "charts-blue",
  fault: "charts-red",
};

const LABEL_WIDTH_PX = 96;
const EDGE_MARGIN_PX = 12;
const TOP_MARGIN_PX = 4;
const BOTTOM_MARGIN_PX = 20;
const ROW_PX = 20;
const BAR_INSET_PX = 3;
const TEXT_INSET_PX = 4;
const MIN_TEXT_PX = 24;
const POINT_PX = 3;
const BAR_ALPHA = 0.35;
const ASYNC_DASH: readonly number[] = [3, 2];
const LABEL_GAP_PX = 8;

function placeLane(
  events: readonly TimelineEvent[],
  finishOf: (event: TimelineEvent) => number,
): PlacedEvent[] {
  const sorted = [...events].sort((a, b) => a.start - b.start);
  const rowEnds: number[] = [];
  return sorted.map((event) => {
    const finish = finishOf(event);
    let row = rowEnds.findIndex((rowEnd) => rowEnd <= event.start);
    if (row < 0) {
      row = rowEnds.length;
      rowEnds.push(finish);
    } else {
      rowEnds[row] = finish;
    }
    return { event, row };
  });
}

export class TimelineView implements ScopeView {
  readonly element: HTMLElement;
  private readonly plot: TimePlot;

  constructor(private readonly context: ViewContext) {
    this.plot = new TimePlot(context, {
      margins: () => ({
        left: LABEL_WIDTH_PX,
        right: EDGE_MARGIN_PX,
        top: TOP_MARGIN_PX,
        bottom: BOTTOM_MARGIN_PX,
      }),
      draw: (frame) => {
        this.draw(frame);
      },
      timeLabels: true,
    });
    this.element = h("div", { class: "scope-view" }, this.plot.element);
  }

  dispose(): void {
    this.plot.dispose();
  }

  private draw(frame: PlotFrame): void {
    const data = this.context.data;
    const events = data.events;
    const context = frame.context;
    context.font = frame.font;
    context.textBaseline = "middle";
    let top = frame.top;
    for (const lane of EVENT_LANES) {
      const placed = placeLane(
        events.filter((event) => event.lane === lane),
        (event) => this.finishOf(frame, event, data.end),
      );
      const rows = Math.max(1, ...placed.map((each) => each.row + 1));
      context.fillStyle = themeColor("foreground");
      context.textAlign = "right";
      context.fillText(LANE_LABELS[lane], frame.left - LABEL_GAP_PX, top + ROW_PX / 2);
      context.save();
      context.beginPath();
      context.rect(frame.left, top, frame.right - frame.left, rows * ROW_PX);
      context.clip();
      for (const { event, row } of placed) {
        this.drawEvent(frame, event, top + row * ROW_PX, LANE_COLORS[lane], data.end);
      }
      context.restore();
      top += rows * ROW_PX;
      context.strokeStyle = themeColor("charts-lines");
      context.beginPath();
      context.moveTo(0, Math.round(top) + 0.5);
      context.lineTo(frame.width, Math.round(top) + 0.5);
      context.stroke();
    }
  }

  private isPoint(frame: PlotFrame, event: TimelineEvent, end: number): boolean {
    return frame.x(event.end ?? end) - frame.x(event.start) < POINT_PX;
  }

  private finishOf(frame: PlotFrame, event: TimelineEvent, end: number): number {
    if (!this.isPoint(frame, event, end)) {
      return event.end ?? end;
    }
    const pixels = POINT_PX + TEXT_INSET_PX * 2 + frame.context.measureText(event.label).width;
    return event.start + (pixels / (frame.right - frame.left)) * (frame.end - frame.start);
  }

  private drawEvent(
    frame: PlotFrame,
    event: TimelineEvent,
    top: number,
    colorName: string,
    end: number,
  ): void {
    const context = frame.context;
    const color = themeColor(colorName);
    const start = frame.x(event.start);
    const finish = frame.x(event.end ?? end);
    const y = top + BAR_INSET_PX;
    const height = ROW_PX - BAR_INSET_PX * 2;
    context.strokeStyle = color;
    context.fillStyle = color;
    const point = this.isPoint(frame, event, end);
    if (point) {
      context.fillRect(start - POINT_PX / 2, y, POINT_PX, height);
    } else {
      context.globalAlpha = BAR_ALPHA;
      context.fillRect(start, y, finish - start, height);
      context.globalAlpha = 1;
      context.setLineDash(event.asynchronous ? ASYNC_DASH : []);
      context.strokeRect(start + 0.5, y + 0.5, finish - start - 1, height - 1);
      context.setLineDash([]);
    }
    const textStart = Math.max(start, frame.left) + TEXT_INSET_PX + (point ? POINT_PX : 0);
    const width = (point ? frame.right : Math.min(finish, frame.right)) - textStart - TEXT_INSET_PX;
    if (width < MIN_TEXT_PX) {
      return;
    }
    context.save();
    context.beginPath();
    context.rect(textStart, top, width, ROW_PX);
    context.clip();
    context.fillStyle = themeColor("foreground");
    context.textAlign = "left";
    context.fillText(event.label, textStart, top + ROW_PX / 2);
    context.restore();
  }
}
