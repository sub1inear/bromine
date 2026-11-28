import type * as vscode from "vscode";
import { activate as activateOs } from "./os/extension";
import { activate as activatePath } from "./path/extension";
import { activate as activateScope } from "./scope/extension";
import { activate as activateSim } from "./sim/extension";

export async function activate(context: vscode.ExtensionContext): Promise<void> {
  activateSim(context);
  activatePath(context);
  activateScope(context);
  await activateOs(context);
}

export function deactivate(): void {}
