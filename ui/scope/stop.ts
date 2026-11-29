import type { HostBridge } from "../shared/bridge";
import { button } from "../shared/dom";
import type { FromScope, StopReason } from "./model";

const KEY_REASONS: Readonly<Record<string, StopReason>> = {
  Escape: "escape",
  " ": "space",
};

export type StopListener = (reason: StopReason, sent: boolean) => void;

export function installStopControls(host: HostBridge, stopped: StopListener): HTMLButtonElement {
  const stop = (reason: StopReason): void => {
    const message: FromScope = { type: "stop", reason };
    const sent = host.status === "open";
    host.send(message);
    stopped(reason, sent);
  };
  window.addEventListener(
    "keydown",
    (event) => {
      const reason = KEY_REASONS[event.key];
      if (reason) {
        stop(reason);
      }
    },
    { capture: true },
  );
  window.addEventListener("blur", () => {
    stop("blur");
  });
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "hidden") {
      stop("hidden");
    }
  });
  window.addEventListener("pagehide", () => {
    stop("close");
  });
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
