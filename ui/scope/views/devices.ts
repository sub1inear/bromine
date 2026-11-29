import { h, icon } from "../../shared/dom";
import { formatNumber, formatTime, withUnit } from "../format";
import type { Device, DeviceSnapshot } from "../model";
import type { ScopeView, ViewContext } from "../views";

const EMPTY_TEXT = "No device data yet";
const TEMPERATURE_UNIT = "°C";
const CURRENT_UNIT = "A";
const VELOCITY_UNIT = "rpm";

function reading(label: string, value: number | null, unit: string): HTMLElement {
  return h(
    "div",
    { class: "scope-device-reading" },
    h("span", { class: "muted" }, label),
    h("span", {}, value === null ? "-" : withUnit(formatNumber(value), unit)),
  );
}

function card(device: Device): HTMLElement {
  const status = device.connected ? "Connected" : "Disconnected";
  const classes = ["scope-device"];
  if (!device.connected) {
    classes.push("disconnected");
  }
  if (device.faults.length > 0) {
    classes.push("faulted");
  }
  return h(
    "div",
    { class: classes.join(" ") },
    h(
      "div",
      { class: "scope-device-header" },
      h("span", { class: "scope-device-port" }, `Port ${String(device.port)}`),
      h("span", {}, device.name),
      h("span", { class: "scope-pane-spacer" }),
      icon(device.connected ? "plug" : "debug-disconnect"),
    ),
    h("div", { class: "muted" }, `${device.kind}, ${status.toLowerCase()}`),
    reading("Temperature", device.temperature, TEMPERATURE_UNIT),
    reading("Current", device.current, CURRENT_UNIT),
    reading("Velocity", device.velocity, VELOCITY_UNIT),
    device.faults.length > 0
      ? h(
          "ul",
          { class: "scope-device-faults" },
          ...device.faults.map((fault) => h("li", {}, fault)),
        )
      : null,
  );
}

export class DevicesView implements ScopeView {
  readonly element: HTMLElement;
  private readonly grid = h("div", { class: "scope-devices" });
  private readonly time = h("span", { class: "muted" });
  private shown: DeviceSnapshot | null | undefined;
  private readonly cleanup: (() => void)[] = [];

  constructor(private readonly context: ViewContext) {
    this.element = h(
      "div",
      { class: "scope-view" },
      h("div", { class: "scope-view-toolbar" }, this.time),
      h("div", { class: "scope-view-scroll" }, this.grid),
    );
    const render = (): void => {
      this.render();
    };
    this.cleanup.push(context.data.onChange(render), context.cursor.onChange(render));
    this.render();
  }

  dispose(): void {
    for (const dispose of this.cleanup.splice(0)) {
      dispose();
    }
  }

  private render(): void {
    const snapshot = this.context.data.devicesAt(this.context.cursor.time);
    if (snapshot === this.shown) {
      return;
    }
    this.shown = snapshot;
    this.time.textContent = snapshot ? `Devices at ${formatTime(snapshot.time)}` : "";
    if (!snapshot || snapshot.devices.length === 0) {
      this.grid.replaceChildren(h("div", { class: "muted" }, EMPTY_TEXT));
      return;
    }
    const devices = [...snapshot.devices].sort((a, b) => a.port - b.port);
    this.grid.replaceChildren(...devices.map(card));
  }
}
