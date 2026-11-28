import type * as vscode from "vscode";
import { activate as activateOs } from "./os/extension";
import { activate as activateSim } from "./sim/extension";

export async function activate(context: vscode.ExtensionContext): Promise<void> {
  activateSim(context);
  await activateOs(context);
}

export function deactivate(): void {}
