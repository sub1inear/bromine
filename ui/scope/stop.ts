import type { HostBridge } from "../shared/bridge";
import { button } from "../shared/dom";
import type { FromScope, StopReason } from "./model";

const KEY_REASONS: Readonly<Record<string, StopReason>> = {
  Escape: "escape",
  " ": "space",
};

export type StopListener = (reason: StopReason, sent: boolean) => void;
export type Stop = (reason: StopReason) => void;

export function createStop(host: HostBridge, stopped: StopListener): Stop {
  return (reason) => {
    const message: FromScope = { type: "stop", reason };
    const sent = host.status === "open";
    host.send(message);
    stopped(reason, sent);
  };
}

export function watchWindow(target: Window, stop: Stop): void {
  target.addEventListener(
    "keydown",
    (event) => {
      const reason = KEY_REASONS[event.key];
      if (reason) {
        stop(reason);
      }
    },
    { capture: true },
  );
  target.addEventListener("blur", () => {
    stop("blur");
  });
  target.document.addEventListener("visibilitychange", () => {
    if (target.document.visibilityState === "hidden") {
      stop("hidden");
    }
  });
  target.addEventListener("pagehide", () => {
    stop("close");
  });
}

export function stopButton(stop: Stop): HTMLButtonElement {
  const element = button(
    "Stop",
    "debug-stop",
    () => {
      stop("button");
    },
    { title: "Stop the robot (Escape or Space)", class: "stop-button" },
  );
  element.addEventListener("pointerdown", () => {
    stop("button");
  });
  return element;
}
