/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import * as vscode from "vscode";
import type { Cli } from "./cli";

const LSUSB = ["lsusb"];
const LSUSB_KIND = "lsusb";

export type PortKind = "v5/system" | "v5/user";

interface Port {
  readonly device: string;
  readonly desc: string;
}

interface PortReport {
  readonly device_type: string;
  readonly devices: readonly Port[];
}

function isPortReport(value: unknown): value is PortReport {
  return (
    typeof value === "object" &&
    value !== null &&
    "device_type" in value &&
    "devices" in value &&
    Array.isArray(value.devices)
  );
}

async function findPorts(cli: Cli, kind: PortKind): Promise<readonly Port[]> {
  try {
    const outcome = await cli.run(LSUSB);
    const data = outcome.results.get(LSUSB_KIND);
    const reports = Array.isArray(data) ? data.filter(isPortReport) : [];
    return reports.find((report) => report.device_type === kind)?.devices ?? [];
  } catch {
    return [];
  }
}

export async function choosePort(
  cli: Cli,
  kind: PortKind = "v5/system",
): Promise<string[] | undefined> {
  const ports = await findPorts(cli, kind);
  if (ports.length <= 1) {
    return [];
  }
  const picked = await vscode.window.showQuickPick(
    ports.map((port) => ({ label: port.device, description: port.desc })),
    { title: "Select V5", placeHolder: "Several V5 devices are connected" },
  );
  return picked ? [picked.label] : undefined;
}
