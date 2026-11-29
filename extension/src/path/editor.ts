import * as vscode from "vscode";
import type { Edit, FromPath, Route, TextEdit, ToPath } from "../../../ui/path/protocol";
import type { Library } from "../../../ui/shared/libraries";
import { UiPanel } from "../shared/uiPanel";
import type { RouteIndex, RouteList } from "./index";
import { libraryExports, STARTER_ROUTE, type Scratch } from "./scratch";
import type { PathServer, RouteSource } from "./server";

const SYNC_DELAY_MS = 150;

interface Target {
  readonly file: string;
  readonly name: string;
}

interface Opened {
  readonly source: RouteSource;
  readonly write: (edits: readonly TextEdit[]) => Promise<void>;
}

const FROM_PATH_TYPES = new Set<unknown>([
  "edit",
  "open",
  "create",
  "export",
  "insert",
  "undo",
  "redo",
  "paste",
  "library",
]);
const FILE_SCHEME = "file";
const LINE_PATTERN = /\r?\n/;
const CRLF = "\r\n";
const LF = "\n";
const LEADING_WHITESPACE = /^\s*/;
const FILES_SECTION = "files";
const AUTO_SAVE = "autoSave";
const SAVE_ON_FOCUS_CHANGE = "onFocusChange";
const SWITCH_QUESTION = "Start over in another library?";
const SWITCH_DETAIL = "The scratch code is cleared, so copy it first if you need it.";
const SWITCH_ACTION = "Start Over";
const NO_INSERT_EDITOR = "Open a file to insert the code into.";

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
  private routesGeneration = 0;
  private timer: NodeJS.Timeout | undefined;
  private queue: Promise<void> = Promise.resolve();
  private lastEditor: vscode.TextEditor | undefined = vscode.window.activeTextEditor;
  private readonly edited = new Map<string, vscode.Uri>();
  private readonly subscriptions: vscode.Disposable[] = [];

  constructor(
    private readonly context: vscode.ExtensionContext,
    private readonly server: PathServer,
    private readonly index: RouteIndex,
    private readonly scratch: Scratch,
  ) {
    this.subscriptions.push(
      vscode.workspace.onDidChangeTextDocument((event) => {
        if (this.isTarget(event.document.uri) && event.contentChanges.length > 0) {
          this.scheduleSync();
        }
      }),
      index.onDidChange((list) => {
        void this.postRoutes(list);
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
    if (!this.target) {
      this.enqueue(() => this.openScratch());
    }
  }

  open(uri: vscode.Uri, name: string): void {
    this.openFile(uri.fsPath, name);
  }

  dispose(): void {
    clearTimeout(this.timer);
    this.panel?.dispose();
    for (const subscription of this.subscriptions) {
      subscription.dispose();
    }
  }

  private openFile(file: string, name: string): void {
    this.target = { file, name };
    this.attach();
    void this.sync();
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
    void this.postRoutes(this.index.list);
    this.index.start();
  }

  private async postRoutes(list: RouteList): Promise<void> {
    const generation = ++this.routesGeneration;
    const routes = await this.server.routes(this.scratch.source).catch(() => []);
    if (generation !== this.routesGeneration) {
      return;
    }
    this.post({
      type: "routes",
      routes: [...list.routes, ...this.scratch.entries(routes)],
      files: [...list.files, this.scratch.sourceFile],
      exports: list.exports.length > 0 ? list.exports : libraryExports(),
    });
  }

  private receive(message: FromPath): void {
    switch (message.type) {
      case "edit":
        this.enqueue(() => this.apply(message.edit));
        break;
      case "open":
        this.openFile(message.file, message.name);
        break;
      case "create":
        this.enqueue(() => this.create(message.file, message.name));
        break;
      case "export":
        void this.export(message.to);
        break;
      case "insert":
        void this.insert(message.code);
        break;
      case "undo":
        this.enqueue(() => this.step(() => this.scratch.undo()));
        break;
      case "redo":
        this.enqueue(() => this.step(() => this.scratch.redo()));
        break;
      case "paste":
        this.enqueue(() => this.paste(message.code));
        break;
      case "library":
        this.enqueue(() => this.switchLibrary(message.library));
        break;
    }
  }

  private isScratch(target: Target | undefined = this.target): boolean {
    return target !== undefined && this.scratch.isFile(target.file);
  }

  private isTarget(uri: vscode.Uri): boolean {
    return (
      this.target !== undefined &&
      !this.isScratch() &&
      vscode.Uri.file(this.target.file).toString() === uri.toString()
    );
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

  private async opened(file: string): Promise<Opened> {
    if (this.scratch.isFile(file)) {
      const source = this.scratch.source;
      return {
        source,
        write: async (edits) => {
          await this.scratch.apply(source.text, edits);
          await this.postRoutes(this.index.list);
        },
      };
    }
    const document = await vscode.workspace.openTextDocument(vscode.Uri.file(file));
    const version = document.version;
    return {
      source: { file, text: document.getText() },
      write: (edits) => this.applyEdits(document, version, edits),
    };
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
      const { source } = await this.opened(target.file);
      route = await this.server.route(source, target.name);
    } catch (caught) {
      error ??= message(caught);
    }
    if (generation !== this.generation || this.target !== target) {
      return;
    }
    this.post({ type: "route", file: target.file, name: target.name, route, error });
    this.postScratch();
  }

  private postScratch(): void {
    if (!this.isScratch()) {
      this.post({ type: "scratch", scratch: null });
      return;
    }
    this.post({ type: "scratch", scratch: this.scratch.state });
    this.post({
      type: "history",
      canUndo: this.scratch.canUndo,
      canRedo: this.scratch.canRedo,
    });
  }

  private enqueue(task: () => Promise<void>): void {
    this.queue = this.queue.then(task).catch((caught: unknown) => {
      this.post({ type: "error", message: message(caught) });
    });
  }

  private async openScratch(): Promise<void> {
    const [first] = await this.server.routes(this.scratch.source);
    if (this.target && !this.isScratch()) {
      return;
    }
    if (first) {
      this.openFile(this.scratch.file, first.name);
    } else {
      await this.create(this.scratch.file, STARTER_ROUTE);
    }
  }

  private async create(file: string, name: string): Promise<void> {
    try {
      const { source, write } = await this.opened(file);
      const result = await this.server.create(source, name);
      await write(result.edits);
    } catch (caught) {
      const error = message(caught);
      if (this.target) {
        await this.sync(error);
      } else {
        void vscode.window.showErrorMessage(`Bromine Path: ${error}`);
      }
      return;
    }
    this.openFile(file, name);
    if (!this.scratch.isFile(file)) {
      await this.index.refresh(false);
    }
  }

  private async step(change: () => Promise<void>): Promise<void> {
    if (!this.isScratch()) {
      return;
    }
    await change();
    await this.postRoutes(this.index.list);
    await this.sync();
  }

  private async paste(code: string): Promise<void> {
    await this.scratch.replace(code);
    await this.postRoutes(this.index.list);
    await this.openScratch();
  }

  private async switchLibrary(library: Library): Promise<void> {
    if (library === this.scratch.state.library) {
      return;
    }
    if (this.scratch.state.code.trim() !== "") {
      const answer = await vscode.window.showWarningMessage(
        SWITCH_QUESTION,
        { modal: true, detail: SWITCH_DETAIL },
        SWITCH_ACTION,
      );
      if (answer !== SWITCH_ACTION) {
        this.postScratch();
        return;
      }
    }
    await this.scratch.switchLibrary(library);
    await this.openScratch();
    await this.postRoutes(this.index.list);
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
      const { source, write } = await this.opened(target.file);
      const result = await this.server.edit(source, target.name, edit);
      await write(result.edits);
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
      const { source } = await this.opened(target.file);
      const result = await this.server.export(source, target.name, to);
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
      (target && !this.isScratch(target)
        ? await vscode.window.showTextDocument(vscode.Uri.file(target.file), { preview: false })
        : undefined);
    if (!editor) {
      void vscode.window.showInformationMessage(NO_INSERT_EDITOR);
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
