import { randomBytes } from "node:crypto";
import * as vscode from "vscode";
import type { FromUi, ToUi, UiApp } from "../../../ui/shared/envelope";

const DIST = "dist";
const UI = "ui";
const CODICONS = "codicons";
const CODICON_CSS = "codicon.css";
const SHARED = "shared";
const STYLE = "style.css";
const SCRIPT = "main.js";
const NONCE_BYTES = 16;

const TITLES: Readonly<Record<UiApp, string>> = {
  path: "Bromine Path",
  scope: "Bromine Scope",
};

const VIEW_TYPES: Readonly<Record<UiApp, string>> = {
  path: "bromine.path",
  scope: "bromine.scope",
};

const open = new Map<UiApp, UiPanel>();

function isFromUi(value: unknown): value is FromUi {
  return typeof value === "object" && value !== null && "kind" in value;
}

function uiHtml(webview: vscode.Webview, extension: vscode.Uri, app: UiApp): string {
  const asset = (...parts: string[]): string =>
    webview.asWebviewUri(vscode.Uri.joinPath(extension, DIST, UI, ...parts)).toString();
  const nonce = randomBytes(NONCE_BYTES).toString("base64");
  const source = webview.cspSource;
  const policy = [
    "default-src 'none'",
    `style-src ${source}`,
    `font-src ${source}`,
    `img-src ${source} data:`,
    `script-src 'nonce-${nonce}'`,
  ].join("; ");
  return `<!DOCTYPE html>
<html lang="en">
<head>
<base href="${asset()}/">
<meta charset="UTF-8">
<meta http-equiv="Content-Security-Policy" content="${policy}">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<link href="${asset(CODICONS, CODICON_CSS)}" rel="stylesheet">
<link href="${asset(SHARED, STYLE)}" rel="stylesheet">
</head>
<body>
<div id="root"></div>
<script nonce="${nonce}" src="${asset(app, SCRIPT)}"></script>
</body>
</html>`;
}

export class UiPanel implements vscode.Disposable {
  private ready = false;
  private readonly pending: ToUi[] = [];
  private readonly received = new vscode.EventEmitter<unknown>();
  private readonly disposed = new vscode.EventEmitter<void>();
  private readonly subscriptions: vscode.Disposable[] = [];
  readonly onMessage = this.received.event;
  readonly onDidDispose = this.disposed.event;

  private constructor(
    readonly app: UiApp,
    private readonly panel: vscode.WebviewPanel,
  ) {
    this.subscriptions.push(
      panel.webview.onDidReceiveMessage((message: unknown) => {
        this.receive(message);
      }),
      panel.onDidDispose(() => {
        this.dispose();
      }),
    );
  }

  static show(extension: vscode.Uri, app: UiApp): UiPanel {
    const existing = open.get(app);
    if (existing) {
      existing.panel.reveal();
      return existing;
    }
    const panel = vscode.window.createWebviewPanel(
      VIEW_TYPES[app],
      TITLES[app],
      vscode.ViewColumn.Active,
      {
        enableScripts: true,
        retainContextWhenHidden: true,
        localResourceRoots: [vscode.Uri.joinPath(extension, DIST, UI)],
      },
    );
    panel.webview.html = uiHtml(panel.webview, extension, app);
    const created = new UiPanel(app, panel);
    open.set(app, created);
    return created;
  }

  post(message: unknown): void {
    const envelope: ToUi = { kind: "message", message };
    if (this.ready) {
      void this.panel.webview.postMessage(envelope);
    } else {
      this.pending.push(envelope);
    }
  }

  dispose(): void {
    if (open.get(this.app) !== this) {
      return;
    }
    open.delete(this.app);
    this.panel.dispose();
    this.disposed.fire();
    for (const subscription of this.subscriptions) {
      subscription.dispose();
    }
    this.received.dispose();
    this.disposed.dispose();
  }

  private receive(message: unknown): void {
    if (!isFromUi(message)) {
      return;
    }
    if (message.kind === "ready") {
      this.ready = true;
      for (const envelope of this.pending.splice(0)) {
        void this.panel.webview.postMessage(envelope);
      }
      return;
    }
    this.received.fire(message.message);
  }
}
