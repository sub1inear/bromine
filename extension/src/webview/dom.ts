/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import type { FromWebview, ToWebview } from "../os/protocol";

export {
  button,
  type ButtonOptions,
  type Child,
  h,
  icon,
  iconButton,
  mount,
  type Props,
} from "../../../ui/shared/dom";

interface VsCodeApi {
  postMessage(message: FromWebview): void;
  getState(): unknown;
  setState(state: unknown): void;
}

declare function acquireVsCodeApi(): VsCodeApi;

const api = acquireVsCodeApi();
const KIB = 1024;
const MIB = KIB * KIB;
const SECOND = 1000;
const MINUTE = 60 * SECOND;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

export function run(command: string, arg?: unknown): void {
  api.postMessage(
    arg === undefined ? { type: "command", command } : { type: "command", command, arg },
  );
}

export function send(message: FromWebview): void {
  api.postMessage(message);
}

export function saved<T>(key: string, fallback: T): T {
  const state = api.getState();
  if (typeof state === "object" && state !== null && key in state) {
    return (state as Record<string, T>)[key] ?? fallback;
  }
  return fallback;
}

export function save(key: string, value: unknown): void {
  const state = api.getState();
  const current = typeof state === "object" && state !== null ? state : {};
  api.setState({ ...current, [key]: value });
}

export function listen(handler: (message: ToWebview) => void): void {
  window.addEventListener("message", (event: MessageEvent<ToWebview>) => {
    handler(event.data);
  });
  send({ type: "ready" });
}

export function bytes(size: number): string {
  if (size < KIB) {
    return `${String(size)} B`;
  }
  if (size < MIB) {
    return `${(size / KIB).toFixed(1)} KiB`;
  }
  return `${(size / MIB).toFixed(2)} MiB`;
}

export function ago(time: number): string {
  const elapsed = Date.now() - time;
  if (elapsed < MINUTE) {
    return "just now";
  }
  if (elapsed < HOUR) {
    return `${String(Math.floor(elapsed / MINUTE))} min ago`;
  }
  if (elapsed < DAY) {
    return `${String(Math.floor(elapsed / HOUR))} h ago`;
  }
  return new Date(time).toLocaleDateString();
}
