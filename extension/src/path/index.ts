import * as path from "node:path";
import * as vscode from "vscode";
import type { ExportTarget, RouteEntry, SourceFile } from "../../../ui/path/protocol";
import type { Projects } from "../os/project";
import type { Cli } from "../shared/cli";
import type { PathServer } from "./server";

export const SOURCE_LANGUAGES = ["c", "cpp"];

const LIST_ARGS = ["path", "list", "--project"];
const LIST_KIND = "path-list";
const SOURCE_GLOB = "**/*.{cpp,cc,cxx,hpp,hh,hxx,h}";
const TEMPLATE_GLOB = "**/*.path-template.json";
const OVERLAY_DELAY_MS = 300;

interface Summary {
  readonly name: string;
  readonly file: string;
  readonly line: number;
}

interface Listing {
  readonly routes: readonly Summary[];
  readonly files: readonly string[];
  readonly exports: readonly ExportTarget[];
}

export interface RouteList {
  readonly routes: readonly RouteEntry[];
  readonly files: readonly SourceFile[];
  readonly exports: readonly ExportTarget[];
}

interface DiskList extends RouteList {
  readonly root: string;
}

const EMPTY: RouteList = { routes: [], files: [], exports: [] };

function fileKey(file: string): string {
  return vscode.Uri.file(file).toString();
}

function isInside(root: string, file: string): boolean {
  const relative = path.relative(root, file);
  return relative !== "" && !relative.startsWith("..") && !path.isAbsolute(relative);
}

function isListing(value: unknown): value is Listing {
  return (
    typeof value === "object" &&
    value !== null &&
    "routes" in value &&
    Array.isArray(value.routes) &&
    "files" in value &&
    Array.isArray(value.files) &&
    "exports" in value &&
    Array.isArray(value.exports)
  );
}

export class RouteIndex implements vscode.Disposable {
  private disk: DiskList | undefined;
  private current: RouteList = EMPTY;
  private watching = false;
  private generation = 0;
  private timer: NodeJS.Timeout | undefined;
  private readonly changed = new vscode.EventEmitter<RouteList>();
  private readonly failed = new vscode.EventEmitter<string>();
  private readonly subscriptions: vscode.Disposable[] = [];
  readonly onDidChange = this.changed.event;
  readonly onDidFail = this.failed.event;

  constructor(
    private readonly cli: Cli,
    private readonly cliReady: () => Promise<void>,
    private readonly projects: Projects,
    private readonly server: PathServer,
    private readonly log: vscode.LogOutputChannel,
  ) {
    const watchers = [SOURCE_GLOB, TEMPLATE_GLOB].map((glob) =>
      vscode.workspace.createFileSystemWatcher(glob, false, true, false),
    );
    const reload = (): void => {
      if (this.watching) {
        void this.refresh(true);
      }
    };
    this.subscriptions.push(
      ...watchers,
      ...watchers.flatMap((watcher) => [watcher.onDidCreate(reload), watcher.onDidDelete(reload)]),
      projects.onDidChange(reload),
      vscode.workspace.onDidSaveTextDocument((document) => {
        if (this.isSource(document)) {
          reload();
        }
      }),
      vscode.workspace.onDidChangeTextDocument((event) => {
        if (this.watching && this.isSource(event.document) && event.contentChanges.length > 0) {
          this.scheduleOverlay();
        }
      }),
    );
  }

  get list(): RouteList {
    return this.current;
  }

  start(): void {
    this.watching = true;
    void this.refresh(true);
  }

  stop(): void {
    this.watching = false;
    clearTimeout(this.timer);
  }

  async refresh(fromDisk: boolean): Promise<void> {
    const root = this.root();
    const generation = ++this.generation;
    if (!root) {
      this.disk = undefined;
      this.publish(generation, EMPTY);
      return;
    }
    try {
      let disk = this.disk;
      if (fromDisk || disk?.root !== root) {
        disk = await this.read(root);
        this.disk = disk;
      }
      this.publish(generation, await this.overlay(disk));
    } catch (error) {
      this.log.warn(`path list ${root}: ${String(error)}`);
      if (generation === this.generation) {
        this.failed.fire(error instanceof Error ? error.message : String(error));
      }
    }
  }

  dispose(): void {
    clearTimeout(this.timer);
    for (const subscription of this.subscriptions) {
      subscription.dispose();
    }
    this.changed.dispose();
    this.failed.dispose();
  }

  private root(): string | undefined {
    return this.projects.active?.root.fsPath ?? vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;
  }

  private isSource(document: vscode.TextDocument): boolean {
    return document.uri.scheme === "file" && SOURCE_LANGUAGES.includes(document.languageId);
  }

  private scheduleOverlay(): void {
    clearTimeout(this.timer);
    this.timer = setTimeout(() => {
      void this.refresh(false);
    }, OVERLAY_DELAY_MS);
  }

  private publish(generation: number, list: RouteList): void {
    if (generation !== this.generation) {
      return;
    }
    this.current = list;
    this.changed.fire(list);
  }

  private async read(root: string): Promise<DiskList> {
    await this.cliReady();
    const outcome = await this.cli.runChecked([...LIST_ARGS, root], { quiet: true });
    const listing = outcome.results.get(LIST_KIND);
    if (!isListing(listing)) {
      throw new Error("path list gave no listing");
    }
    return {
      root,
      routes: listing.routes.map((route) => ({
        name: route.name,
        file: path.join(root, route.file),
        label: route.file,
        line: route.line,
      })),
      files: listing.files.map((file) => ({ file: path.join(root, file), label: file })),
      exports: listing.exports,
    };
  }

  private async overlay(disk: DiskList): Promise<RouteList> {
    const byFile = new Map<string, RouteEntry[]>();
    for (const route of disk.routes) {
      const key = fileKey(route.file);
      byFile.set(key, [...(byFile.get(key) ?? []), route]);
    }
    const dirty = vscode.workspace.textDocuments.filter(
      (document) =>
        document.isDirty && this.isSource(document) && isInside(disk.root, document.uri.fsPath),
    );
    for (const document of dirty) {
      const file = document.uri.fsPath;
      const routes = await this.server
        .routes({ file, text: document.getText() })
        .catch(() => undefined);
      if (!routes) {
        continue;
      }
      const label = path.relative(disk.root, file);
      byFile.set(
        fileKey(file),
        routes.map((route) => ({ name: route.name, file, label, line: route.range.line })),
      );
    }
    return { routes: [...byFile.values()].flat(), files: disk.files, exports: disk.exports };
  }
}
