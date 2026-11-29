import { button, h, icon } from "../dom";
import type { UiApp } from "../envelope";
import { rememberedProject, rememberProject } from "./handles";
import { ProjectMirror, PROJECT_ROOT } from "./mirror";
import { HostModule, type HostReply } from "./module";

interface PermissionHandle {
  queryPermission(options: { mode: "readwrite" }): Promise<PermissionState>;
  requestPermission(options: { mode: "readwrite" }): Promise<PermissionState>;
}

interface DirectoryPicker {
  showDirectoryPicker(options: {
    mode: "readwrite";
    id: string;
  }): Promise<FileSystemDirectoryHandle>;
}

const POLL_MS = 500;
const REFRESH_MS = 3000;
const PICKER_ID = "bromine-project";
const GRANTED: PermissionState = "granted";
const ABORT_ERROR = "AbortError";
const READ_ONLY_TEXT = "This browser cannot save to folders, so changes stay in this tab.";
const PRIVACY_TEXT = "Files are read and written on this computer. Nothing is uploaded.";
const LOADING_TEXT = "Reading the project";

function pickerAvailable(): boolean {
  return "showDirectoryPicker" in window;
}

function describe(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

export class SiteHost {
  private module: HostModule | undefined;
  private mirror: ProjectMirror | undefined;
  private readonly pending: unknown[] = [];
  private readonly opened: (() => void)[] = [];
  private readonly prompt: HTMLElement;
  private readonly status = h("p", { class: "site-open-status" });
  private busy = false;

  constructor(
    private readonly app: UiApp,
    private readonly emit: (message: unknown) => void,
  ) {
    this.prompt = h("div", { class: "site-open" });
    void this.showPrompt();
  }

  onOpen(listener: () => void): void {
    this.opened.push(listener);
  }

  send(message: unknown): void {
    if (!this.module) {
      this.pending.push(message);
      return;
    }
    this.deliver(this.module.call({ op: "receive", app: this.app, message }));
  }

  private deliver(reply: HostReply): void {
    if ("error" in reply) {
      this.emit({ type: "error", message: reply.error });
    } else {
      for (const message of reply.messages) {
        this.emit(message);
      }
    }
    void this.flush();
  }

  private async flush(): Promise<void> {
    try {
      await this.mirror?.flush();
    } catch (error) {
      this.emit({ type: "error", message: `Could not save: ${describe(error)}` });
    }
  }

  private async showPrompt(): Promise<void> {
    const remembered = pickerAvailable() ? await rememberedProject() : undefined;
    const choose = button(
      "Open Project Folder",
      "folder-opened",
      () => {
        void this.choose();
      },
      { primary: true },
    );
    const reopen = remembered
      ? button(`Reopen ${remembered.name}`, "history", () => {
          void this.reopen(remembered);
        })
      : null;
    const notes = pickerAvailable()
      ? [h("p", { class: "muted" }, PRIVACY_TEXT)]
      : [h("p", { class: "muted" }, PRIVACY_TEXT), h("p", { class: "muted" }, READ_ONLY_TEXT)];
    this.prompt.replaceChildren(
      h(
        "div",
        { class: "site-open-card" },
        h("h1", {}, icon(this.app === "path" ? "milestone" : "pulse"), this.title()),
        h("p", {}, "Pick the folder that holds your project.pros."),
        h("div", { class: "site-open-actions" }, reopen, choose),
        ...notes,
        this.status,
      ),
    );
    document.body.append(this.prompt);
  }

  private title(): string {
    return this.app === "path" ? "Bromine Path" : "Bromine Scope";
  }

  private async reopen(handle: FileSystemDirectoryHandle): Promise<void> {
    const permissions = handle as unknown as PermissionHandle;
    const state =
      (await permissions.queryPermission({ mode: "readwrite" })) === GRANTED
        ? GRANTED
        : await permissions.requestPermission({ mode: "readwrite" });
    if (state === GRANTED) {
      await this.load(() => ProjectMirror.fromHandle(handle));
    }
  }

  private async choose(): Promise<void> {
    if (!pickerAvailable()) {
      this.chooseFiles();
      return;
    }
    let handle: FileSystemDirectoryHandle;
    try {
      handle = await (window as unknown as DirectoryPicker).showDirectoryPicker({
        mode: "readwrite",
        id: PICKER_ID,
      });
    } catch (error) {
      if (!(error instanceof DOMException && error.name === ABORT_ERROR)) {
        this.status.textContent = describe(error);
      }
      return;
    }
    await rememberProject(handle);
    await this.load(() => ProjectMirror.fromHandle(handle));
  }

  private chooseFiles(): void {
    const input = h("input", { attrs: { type: "file", webkitdirectory: "", multiple: "" } });
    input.addEventListener("change", () => {
      const files = [...(input.files ?? [])];
      if (files.length > 0) {
        void this.load(() => ProjectMirror.fromFiles(files));
      }
    });
    input.click();
  }

  private async load(read: () => Promise<ProjectMirror>): Promise<void> {
    if (this.busy) {
      return;
    }
    this.busy = true;
    this.status.textContent = LOADING_TEXT;
    try {
      const mirror = await read();
      const module = await HostModule.load(mirror.root);
      this.mirror = mirror;
      this.module = module;
      this.prompt.remove();
      for (const listener of this.opened) {
        listener();
      }
      this.deliver(module.call({ op: "start", app: this.app, project: PROJECT_ROOT }));
      for (const message of this.pending.splice(0)) {
        this.send(message);
      }
      this.startPolling(module, mirror);
    } catch (error) {
      this.status.textContent = describe(error);
    } finally {
      this.busy = false;
    }
  }

  private startPolling(module: HostModule, mirror: ProjectMirror): void {
    setInterval(() => {
      this.deliver(module.call({ op: "poll", app: this.app }));
    }, POLL_MS);
    let refreshing = false;
    const refresh = async (rescan: boolean): Promise<void> => {
      if (refreshing) {
        return;
      }
      refreshing = true;
      try {
        if (rescan) {
          await mirror.rescan();
        }
        await mirror.refresh();
      } finally {
        refreshing = false;
      }
    };
    setInterval(() => {
      void refresh(false);
    }, REFRESH_MS);
    window.addEventListener("focus", () => {
      void refresh(true);
    });
  }
}
