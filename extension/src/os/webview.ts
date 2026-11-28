/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import { randomBytes } from "node:crypto";
import * as vscode from "vscode";
import type { FromWebview, ToWebview } from "./protocol";

const DIST = "dist";
const WEBVIEW = "webview";
const CODICONS = "codicons";
const CODICON_CSS = "codicon.css";
const STYLE = "style.css";
const LOGOS = "logos";
const NONCE_BYTES = 16;
const COMMAND_PREFIX = "bromine.";
const HTTPS = "https";

export type Page = "dashboard" | "catalog" | "settings";

export function webviewOptions(extension: vscode.Uri): vscode.WebviewOptions {
  return {
    enableScripts: true,
    localResourceRoots: [vscode.Uri.joinPath(extension, DIST)],
  };
}

export function logoUri(webview: vscode.Webview, extension: vscode.Uri, logo: string): string {
  return webview
    .asWebviewUri(vscode.Uri.joinPath(extension, DIST, LOGOS, `${logo}.png`))
    .toString();
}

export function webviewHtml(
  webview: vscode.Webview,
  extension: vscode.Uri,
  page: Page,
  part = "",
): string {
  const asset = (...parts: string[]): string =>
    webview.asWebviewUri(vscode.Uri.joinPath(extension, DIST, ...parts)).toString();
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
<meta charset="UTF-8">
<meta http-equiv="Content-Security-Policy" content="${policy}">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<link href="${asset(CODICONS, CODICON_CSS)}" rel="stylesheet">
<link href="${asset(WEBVIEW, STYLE)}" rel="stylesheet">
</head>
<body class="page-${page}" data-part="${part}">
<div id="root"></div>
<script nonce="${nonce}" src="${asset(WEBVIEW, `${page}.js`)}"></script>
</body>
</html>`;
}

export function post(webview: vscode.Webview, message: ToWebview): void {
  void webview.postMessage(message);
}

export function isMessage(value: unknown): value is FromWebview {
  return typeof value === "object" && value !== null && "type" in value;
}

export function openLink(message: FromWebview): void {
  if (message.type !== "open") {
    return;
  }
  const uri = vscode.Uri.parse(message.url, true);
  if (uri.scheme === HTTPS) {
    void vscode.env.openExternal(uri);
  }
}

export function runCommand(message: FromWebview): void {
  if (message.type !== "command" || !message.command.startsWith(COMMAND_PREFIX)) {
    return;
  }
  void vscode.commands.executeCommand(message.command, message.arg);
}
