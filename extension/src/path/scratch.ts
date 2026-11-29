import * as vscode from "vscode";
import type {
  ExportTarget,
  Route,
  RouteEntry,
  ScratchState,
  SourceFile,
  TextEdit,
} from "../../../ui/path/protocol";
import { LIBRARIES, type Library, libraryNamed } from "../../../ui/shared/libraries";
import type { RouteSource } from "./server";

const STATE_KEY = "bromine.path.scratch";
const FILE_NAME = "scratch.cpp";
const LABEL = "Scratch";
const DEFAULT_LIBRARY: Library = "lemlib";
const HISTORY_LIMIT = 100;
const UTF8 = "utf8";

export const STARTER_ROUTE = "autonomous";

function applyEdits(text: string, edits: readonly TextEdit[]): string {
  let bytes = Buffer.from(text, UTF8);
  for (const edit of [...edits].sort((first, second) => second.start - first.start)) {
    bytes = Buffer.concat([
      bytes.subarray(0, edit.start),
      Buffer.from(edit.newText, UTF8),
      bytes.subarray(edit.end),
    ]);
  }
  return bytes.toString(UTF8);
}

function stored(value: unknown): ScratchState {
  if (typeof value !== "object" || value === null) {
    return { library: DEFAULT_LIBRARY, code: "" };
  }
  const library = "library" in value ? libraryNamed(value.library) : undefined;
  const code = "code" in value && typeof value.code === "string" ? value.code : "";
  return { library: library ?? DEFAULT_LIBRARY, code };
}

export function libraryExports(): ExportTarget[] {
  return LIBRARIES.map((library) => ({ to: library.name, label: library.label }));
}

export class Scratch {
  readonly file: string;
  private undoStack: string[] = [];
  private redoStack: string[] = [];

  constructor(
    private readonly memento: vscode.Memento,
    storage: vscode.Uri,
  ) {
    this.file = vscode.Uri.joinPath(storage, FILE_NAME).fsPath;
  }

  get state(): ScratchState {
    return stored(this.memento.get(STATE_KEY));
  }

  get source(): RouteSource {
    const state = this.state;
    return { file: this.file, text: state.code, dialect: state.library };
  }

  get canUndo(): boolean {
    return this.undoStack.length > 0;
  }

  get canRedo(): boolean {
    return this.redoStack.length > 0;
  }

  get sourceFile(): SourceFile {
    return { file: this.file, label: LABEL };
  }

  isFile(file: string): boolean {
    return file === this.file;
  }

  entries(routes: readonly Route[]): RouteEntry[] {
    return routes.map((route) => ({
      name: route.name,
      file: this.file,
      label: LABEL,
      line: route.range.line,
    }));
  }

  async replace(code: string): Promise<void> {
    const previous = this.state.code;
    if (code === previous) {
      return;
    }
    this.undoStack.push(previous);
    if (this.undoStack.length > HISTORY_LIMIT) {
      this.undoStack.shift();
    }
    this.redoStack = [];
    await this.store(code);
  }

  async apply(text: string, edits: readonly TextEdit[]): Promise<void> {
    if (text !== this.state.code) {
      throw new Error("the scratch code changed while the edit was being made");
    }
    await this.replace(applyEdits(text, edits));
  }

  async undo(): Promise<void> {
    const code = this.undoStack.pop();
    if (code !== undefined) {
      this.redoStack.push(this.state.code);
      await this.store(code);
    }
  }

  async redo(): Promise<void> {
    const code = this.redoStack.pop();
    if (code !== undefined) {
      this.undoStack.push(this.state.code);
      await this.store(code);
    }
  }

  async switchLibrary(library: Library): Promise<void> {
    this.undoStack = [];
    this.redoStack = [];
    await this.memento.update(STATE_KEY, { library, code: "" } satisfies ScratchState);
  }

  private async store(code: string): Promise<void> {
    await this.memento.update(STATE_KEY, { ...this.state, code } satisfies ScratchState);
  }
}
