import type * as vscode from "vscode";
import { activate as activateOs } from "./os/extension";
import { activate as activatePath } from "./path/extension";
import { activate as activateScope } from "./scope/extension";
import { activate as activateSim } from "./sim/extension";

export async function activate(context: vscode.ExtensionContext): Promise<void> {
  const os = activateOs(context);
  activateSim(context, os);
  activatePath(context, os);
  activateScope(context, os);
  await os.started;
}

export function deactivate(): void {}
