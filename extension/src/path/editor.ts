import * as vscode from "vscode";
import type { Edit, FromPath, Route, TextEdit, ToPath } from "../../../ui/path/protocol";
import { UiPanel } from "../shared/uiPanel";
import type { RouteIndex } from "./index";
import type { PathServer } from "./server";

const SYNC_DELAY_MS = 150;

interface Target {
  readonly uri: vscode.Uri;
  readonly name: string;
}

const FROM_PATH_TYPES = new Set<unknown>(["edit", "open", "create"]);

function isFromPath(value: unknown): value is FromPath {
  return (
    typeof value === "object" &&
    value !== null &&
    "type" in value &&
    FROM_PATH_TYPES.has(value.type)
  );
}

function message(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function toRange(edit: TextEdit): vscode.Range {
  const { start, end } = edit.range;
  return new vscode.Range(start.line, start.character, end.line, end.character);
}

export class PathEditor implements vscode.Disposable {
  private panel: UiPanel | undefined;
  private target: Target | undefined;
  private generation = 0;
  private timer: NodeJS.Timeout | undefined;
  private queue: Promise<void> = Promise.resolve();
  private readonly subscriptions: vscode.Disposable[] = [];

  constructor(
    private readonly extension: vscode.Uri,
    private readonly server: PathServer,
    private readonly index: RouteIndex,
  ) {
    this.subscriptions.push(
      vscode.workspace.onDidChangeTextDocument((event) => {
        if (this.isTarget(event.document.uri) && event.contentChanges.length > 0) {
          this.scheduleSync();
        }
      }),
      index.onDidChange((list) => {
        this.post({ type: "routes", routes: list.routes, files: list.files });
      }),
    );
  }

  show(): void {
    this.attach();
  }

  open(uri: vscode.Uri, name: string): void {
    this.target = { uri, name };
    this.attach();
    void this.sync();
  }

  dispose(): void {
    clearTimeout(this.timer);
    this.panel?.dispose();
    for (const subscription of this.subscriptions) {
      subscription.dispose();
    }
  }

  private attach(): void {
    const panel = UiPanel.show(this.extension, "path");
    if (panel === this.panel) {
      return;
    }
    this.panel = panel;
    const received = panel.onMessage((value) => {
      if (isFromPath(value)) {
        this.receive(value);
      }
    });
    panel.onDidDispose(() => {
      received.dispose();
      if (this.panel === panel) {
        this.panel = undefined;
        this.target = undefined;
        clearTimeout(this.timer);
        this.index.stop();
      }
    });
    const list = this.index.list;
    this.post({ type: "routes", routes: list.routes, files: list.files });
    this.index.start();
  }

  private receive(message: FromPath): void {
    switch (message.type) {
      case "edit":
        this.enqueue(() => this.apply(message.edit));
        break;
      case "open":
        this.open(vscode.Uri.file(message.file), message.name);
        break;
      case "create":
        this.enqueue(() => this.create(vscode.Uri.file(message.file), message.name));
        break;
      case "undo":
      case "redo":
        break;
    }
  }

  private isTarget(uri: vscode.Uri): boolean {
    return this.target?.uri.toString() === uri.toString();
  }

  private post(message: ToPath): void {
    this.panel?.post(message);
  }

  private scheduleSync(): void {
    clearTimeout(this.timer);
    this.timer = setTimeout(() => {
      void this.sync();
    }, SYNC_DELAY_MS);
  }

  private async sync(editError: string | null = null): Promise<void> {
    const target = this.target;
    if (!target) {
      return;
    }
    const generation = ++this.generation;
    let route: Route | null = null;
    let error = editError;
    try {
      const document = await vscode.workspace.openTextDocument(target.uri);
      route = await this.server.route(target.uri.fsPath, document.getText(), target.name);
    } catch (caught) {
      error ??= message(caught);
    }
    if (generation !== this.generation || this.target !== target) {
      return;
    }
    this.post({ type: "route", file: target.uri.fsPath, name: target.name, route, error });
  }

  private enqueue(task: () => Promise<void>): void {
    this.queue = this.queue.then(task);
  }

  private async create(uri: vscode.Uri, name: string): Promise<void> {
    try {
      const document = await vscode.workspace.openTextDocument(uri);
      const version = document.version;
      const result = await this.server.create(uri.fsPath, document.getText(), name);
      await this.applyEdits(document, version, result.edits);
    } catch (caught) {
      const error = message(caught);
      if (this.target) {
        await this.sync(error);
      } else {
        void vscode.window.showErrorMessage(`Bromine Path: ${error}`);
      }
      return;
    }
    this.open(uri, name);
    await this.index.refresh(false);
  }

  private async applyEdits(
    document: vscode.TextDocument,
    version: number,
    edits: readonly TextEdit[],
  ): Promise<void> {
    if (document.version !== version) {
      throw new Error("the file changed while the edit was being made");
    }
    const workspaceEdit = new vscode.WorkspaceEdit();
    for (const textEdit of edits) {
      workspaceEdit.replace(document.uri, toRange(textEdit), textEdit.newText);
    }
    if (!(await vscode.workspace.applyEdit(workspaceEdit))) {
      throw new Error("the edit could not be applied");
    }
  }

  private async apply(edit: Edit): Promise<void> {
    const target = this.target;
    if (!target) {
      return;
    }
    let error: string | null = null;
    try {
      const document = await vscode.workspace.openTextDocument(target.uri);
      const version = document.version;
      const result = await this.server.edit(
        target.uri.fsPath,
        document.getText(),
        target.name,
        edit,
      );
      await this.applyEdits(document, version, result.edits);
    } catch (caught) {
      error = message(caught);
    }
    await this.sync(error);
  }
}
