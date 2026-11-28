/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import * as path from "node:path";
import * as vscode from "vscode";

const OUTPUT_NAME = "Bromine OS Build";
const DIAGNOSTIC_SOURCE = "gcc";
const ESCAPE = "\u001b";
const ANSI_ESCAPE = new RegExp(`${ESCAPE}\\[[0-9;]*[A-Za-z]`, "g");
const DIAGNOSTIC = /^(.+?):(\d+):(?:(\d+):)?\s+(fatal error|error|warning|note):\s+(.*)$/;
const FIRST_LINE = 1;
const FIRST_COLUMN = 1;

const SEVERITIES: Readonly<Record<string, vscode.DiagnosticSeverity>> = {
  "fatal error": vscode.DiagnosticSeverity.Error,
  error: vscode.DiagnosticSeverity.Error,
  warning: vscode.DiagnosticSeverity.Warning,
};

export class BuildOutput implements vscode.Disposable {
  private readonly channel = vscode.window.createOutputChannel(OUTPUT_NAME);
  private readonly diagnostics = vscode.languages.createDiagnosticCollection(DIAGNOSTIC_SOURCE);
  private readonly files = new Map<string, vscode.Diagnostic[]>();
  private root = "";
  private last: { readonly uri: vscode.Uri; readonly diagnostic: vscode.Diagnostic } | undefined;

  start(root: vscode.Uri, title: string): void {
    this.root = root.fsPath;
    this.files.clear();
    this.last = undefined;
    this.diagnostics.clear();
    this.channel.clear();
    this.channel.appendLine(title);
  }

  line(raw: string): void {
    const text = raw.replace(ANSI_ESCAPE, "");
    this.channel.appendLine(text);
    const match = DIAGNOSTIC.exec(text);
    if (!match) {
      return;
    }
    const [, file = "", line = "", column, kind = "", message = ""] = match;
    const uri = vscode.Uri.file(path.resolve(this.root, file));
    const position = new vscode.Position(
      Math.max(Number(line), FIRST_LINE) - FIRST_LINE,
      Math.max(Number(column ?? FIRST_COLUMN), FIRST_COLUMN) - FIRST_COLUMN,
    );
    const range = new vscode.Range(position, position);
    const severity = SEVERITIES[kind];
    if (severity === undefined) {
      if (this.last) {
        const { diagnostic } = this.last;
        diagnostic.relatedInformation = [
          ...(diagnostic.relatedInformation ?? []),
          new vscode.DiagnosticRelatedInformation(new vscode.Location(uri, range), message),
        ];
        this.publish(this.last.uri);
      }
      return;
    }
    const diagnostic = new vscode.Diagnostic(range, message, severity);
    diagnostic.source = DIAGNOSTIC_SOURCE;
    const key = uri.toString();
    this.files.set(key, [...(this.files.get(key) ?? []), diagnostic]);
    this.last = { uri, diagnostic };
    this.publish(uri);
  }

  errors(): number {
    let count = 0;
    for (const diagnostics of this.files.values()) {
      count += diagnostics.filter(
        (diagnostic) => diagnostic.severity === vscode.DiagnosticSeverity.Error,
      ).length;
    }
    return count;
  }

  show(): void {
    this.channel.show(true);
  }

  dispose(): void {
    this.channel.dispose();
    this.diagnostics.dispose();
  }

  private publish(uri: vscode.Uri): void {
    this.diagnostics.set(uri, this.files.get(uri.toString()));
  }
}
