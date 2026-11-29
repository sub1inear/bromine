import * as vscode from "vscode";
import type { Route } from "../../../ui/path/protocol";
import type { Projects } from "../os/project";
import type { Cli } from "../shared/cli";
import { PathEditor } from "./editor";
import { RouteIndex, SOURCE_LANGUAGES } from "./index";
import { Scratch } from "./scratch";
import { PathServer } from "./server";

const OPEN_COMMAND = "bromine.path.open";
const LENS_TITLE = "Open in Bromine Path";

const SOURCE_SELECTOR: vscode.DocumentSelector = SOURCE_LANGUAGES.map((language) => ({
  language,
  scheme: "file",
}));

export interface PathServices {
  readonly cli: Cli;
  readonly cliReady: () => Promise<void>;
  readonly log: vscode.LogOutputChannel;
  readonly projects: Projects;
}

function byteOffset(document: vscode.TextDocument, position: vscode.Position): number {
  const before = document.getText(new vscode.Range(new vscode.Position(0, 0), position));
  return Buffer.byteLength(before, "utf8");
}

class RouteLenses implements vscode.CodeLensProvider {
  constructor(
    private readonly server: PathServer,
    private readonly log: vscode.LogOutputChannel,
  ) {}

  async provideCodeLenses(
    document: vscode.TextDocument,
    token: vscode.CancellationToken,
  ): Promise<vscode.CodeLens[]> {
    let routes: Route[];
    try {
      routes = await this.server.routes({ file: document.uri.fsPath, text: document.getText() });
    } catch (error) {
      this.log.debug(`path routes ${document.uri.fsPath}: ${String(error)}`);
      return [];
    }
    if (token.isCancellationRequested) {
      return [];
    }
    return routes.map((route) => {
      const line = new vscode.Range(route.range.line - 1, 0, route.range.line - 1, 0);
      return new vscode.CodeLens(line, {
        title: LENS_TITLE,
        command: OPEN_COMMAND,
        arguments: [document.uri, route.name],
      });
    });
  }
}

async function pickRoute(
  server: PathServer,
): Promise<{ uri: vscode.Uri; name: string } | null | undefined> {
  const editor = vscode.window.activeTextEditor;
  if (!editor || !SOURCE_LANGUAGES.includes(editor.document.languageId)) {
    return undefined;
  }
  const document = editor.document;
  const routes = await server.routes({ file: document.uri.fsPath, text: document.getText() });
  const cursor = byteOffset(document, editor.selection.active);
  const containing = routes.find(
    (route) => route.range.start <= cursor && cursor <= route.range.end,
  );
  if (containing) {
    return { uri: document.uri, name: containing.name };
  }
  if (routes.length === 0) {
    return undefined;
  }
  const picked = await vscode.window.showQuickPick(
    routes.map((route) => ({ label: route.name, description: `line ${String(route.range.line)}` })),
    { placeHolder: "Route to open" },
  );
  return picked ? { uri: document.uri, name: picked.label } : null;
}

export function activate(context: vscode.ExtensionContext, services: PathServices): void {
  const server = new PathServer(services.cli, services.cliReady, services.log);
  const index = new RouteIndex(
    services.cli,
    services.cliReady,
    services.projects,
    server,
    services.log,
  );
  const scratch = new Scratch(context.globalState, context.globalStorageUri);
  const editor = new PathEditor(context, server, index, scratch);
  context.subscriptions.push(
    server,
    index,
    editor,
    vscode.languages.registerCodeLensProvider(
      SOURCE_SELECTOR,
      new RouteLenses(server, services.log),
    ),
    vscode.commands.registerCommand(OPEN_COMMAND, async (uri?: unknown, name?: unknown) => {
      if (uri instanceof vscode.Uri && typeof name === "string") {
        editor.open(uri, name);
        return;
      }
      try {
        const picked = await pickRoute(server);
        if (picked) {
          editor.open(picked.uri, picked.name);
        } else if (picked === undefined) {
          editor.show();
        }
      } catch (error) {
        void vscode.window.showErrorMessage(`Bromine Path: ${String(error)}`);
      }
    }),
  );
}
