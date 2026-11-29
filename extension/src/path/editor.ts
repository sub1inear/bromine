import * as vscode from "vscode";
import type { Edit, FromPath, Route, TextEdit, ToPath } from "../../../ui/path/protocol";
import { UiPanel } from "../shared/uiPanel";
import type { RouteIndex, RouteList } from "./index";
import type { PathServer } from "./server";

const SYNC_DELAY_MS = 150;

interface Target {
  readonly uri: vscode.Uri;
  readonly name: string;
}

const FROM_PATH_TYPES = new Set<unknown>(["edit", "open", "create", "export", "insert"]);
const FILE_SCHEME = "file";
const LINE_PATTERN = /\r?\n/;
const CRLF = "\r\n";
const LF = "\n";
const LEADING_WHITESPACE = /^\s*/;
const FILES_SECTION = "files";
const AUTO_SAVE = "autoSave";
const SAVE_ON_FOCUS_CHANGE = "onFocusChange";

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
  private lastEditor: vscode.TextEditor | undefined = vscode.window.activeTextEditor;
  private readonly edited = new Map<string, vscode.Uri>();
  private readonly subscriptions: vscode.Disposable[] = [];

  constructor(
    private readonly context: vscode.ExtensionContext,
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
        this.postRoutes(list);
      }),
      index.onDidFail((reason) => {
        this.post({ type: "error", message: `Could not list routes: ${reason}` });
      }),
      vscode.window.onDidChangeActiveTextEditor((editor) => {
        if (editor?.document.uri.scheme === FILE_SCHEME) {
          this.lastEditor = editor;
        }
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
    const panel = UiPanel.show(this.context, "path");
    if (panel === this.panel) {
      return;
    }
    this.panel = panel;
    const received = panel.onMessage((value) => {
      if (isFromPath(value)) {
        this.receive(value);
      }
    });
    panel.onDidDeactivate(() => {
      void this.saveOnFocusChange();
    });
    panel.onDidDispose(() => {
      void this.saveOnFocusChange();
      received.dispose();
      if (this.panel === panel) {
        this.panel = undefined;
        this.target = undefined;
        clearTimeout(this.timer);
        this.index.stop();
      }
    });
    this.postRoutes(this.index.list);
    this.index.start();
  }

  private postRoutes(list: RouteList): void {
    this.post({ type: "routes", routes: list.routes, files: list.files, exports: list.exports });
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
      case "export":
        void this.export(message.to);
        break;
      case "insert":
        void this.insert(message.code);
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
    this.queue = this.queue.then(task).catch((caught: unknown) => {
      this.post({ type: "error", message: message(caught) });
    });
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
    this.edited.set(document.uri.toString(), document.uri);
  }

  private async saveOnFocusChange(): Promise<void> {
    const uris = [...this.edited.values()];
    this.edited.clear();
    const saves = uris
      .filter(
        (uri) =>
          vscode.workspace.getConfiguration(FILES_SECTION, uri).get<string>(AUTO_SAVE) ===
          SAVE_ON_FOCUS_CHANGE,
      )
      .map((uri) =>
        vscode.workspace.textDocuments.find(
          (document) => document.uri.toString() === uri.toString() && document.isDirty,
        ),
      )
      .filter((document) => document !== undefined)
      .map((document) => document.save());
    await Promise.all(saves);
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

  private async export(to: string): Promise<void> {
    const target = this.target;
    if (!target) {
      return;
    }
    try {
      const document = await vscode.workspace.openTextDocument(target.uri);
      const result = await this.server.export(
        target.uri.fsPath,
        document.getText(),
        target.name,
        to,
      );
      this.post({ type: "exported", to, insert: true, ...result });
    } catch (caught) {
      this.post({ type: "error", message: message(caught) });
    }
  }

  private insertionEditor(): vscode.TextEditor | undefined {
    const visible = vscode.window.visibleTextEditors;
    if (this.lastEditor && visible.includes(this.lastEditor)) {
      return this.lastEditor;
    }
    return visible.find((editor) => this.isTarget(editor.document.uri));
  }

  private async insert(code: string): Promise<void> {
    const target = this.target;
    const editor =
      this.insertionEditor() ??
      (target ? await vscode.window.showTextDocument(target.uri, { preview: false }) : undefined);
    if (!editor) {
      return;
    }
    const line = editor.document.lineAt(editor.selection.active.line).text;
    const indent = LEADING_WHITESPACE.exec(line)?.[0] ?? "";
    const lineBreak = editor.document.eol === vscode.EndOfLine.CRLF ? CRLF : LF;
    const text = code.split(LINE_PATTERN).join(`${lineBreak}${indent}`);
    await editor.edit((builder) => {
      builder.replace(editor.selection, text);
    });
    await vscode.window.showTextDocument(editor.document, editor.viewColumn);
  }
}
