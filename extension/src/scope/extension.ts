import * as vscode from "vscode";
import { UiPanel } from "../shared/uiPanel";

export function activate(context: vscode.ExtensionContext): void {
  context.subscriptions.push(
    vscode.commands.registerCommand("bromine.scope.open", () => {
      UiPanel.show(context.extensionUri, "scope");
    }),
  );
}
