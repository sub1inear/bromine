import { Directory, File, type Inode, PreopenDirectory } from "@bjorn3/browser_wasi_shim";

export const PROJECT_ROOT = "/project";

const MAX_FILE_BYTES = 2 * 1024 * 1024;
const HIDDEN_PREFIX = ".";
const SKIPPED_DIRECTORIES = new Set(["bin", "build", "firmware", "node_modules"]);
const TEMPORARY_SUFFIX = ".tmp";
const SEPARATOR = "/";

interface Tracked {
  readonly parent: Directory;
  readonly name: string;
  inode: File;
  data: Uint8Array;
  handle: FileSystemFileHandle | null;
  modified: number;
}

function skipDirectory(name: string): boolean {
  return name.startsWith(HIDDEN_PREFIX) || SKIPPED_DIRECTORIES.has(name);
}

function join(prefix: string, name: string): string {
  return prefix === "" ? name : `${prefix}${SEPARATOR}${name}`;
}

export class ProjectMirror {
  readonly root = new PreopenDirectory(PROJECT_ROOT, new Map<string, Inode>());
  private readonly tracked = new Map<string, Tracked>();

  private constructor(
    readonly name: string,
    private readonly handle: FileSystemDirectoryHandle | null,
  ) {}

  get writable(): boolean {
    return this.handle !== null;
  }

  static async fromHandle(handle: FileSystemDirectoryHandle): Promise<ProjectMirror> {
    const mirror = new ProjectMirror(handle.name, handle);
    await mirror.scan(handle, mirror.root.dir, "");
    return mirror;
  }

  static async fromFiles(files: readonly globalThis.File[]): Promise<ProjectMirror> {
    const [first] = files;
    const rootName = first?.webkitRelativePath.split(SEPARATOR)[0] ?? "";
    const mirror = new ProjectMirror(rootName, null);
    for (const file of files) {
      const parts = file.webkitRelativePath.split(SEPARATOR).slice(1);
      const name = parts.pop();
      if (!name || parts.some(skipDirectory) || file.size > MAX_FILE_BYTES) {
        continue;
      }
      let directory = mirror.root.dir;
      for (const part of parts) {
        const existing = directory.contents.get(part);
        if (existing instanceof Directory) {
          directory = existing;
        } else {
          const created = new Directory(new Map<string, Inode>());
          directory.contents.set(part, created);
          directory = created;
        }
      }
      const data = new Uint8Array(await file.arrayBuffer());
      mirror.track(
        join(parts.join(SEPARATOR), name),
        directory,
        name,
        data,
        null,
        file.lastModified,
      );
    }
    return mirror;
  }

  async rescan(): Promise<void> {
    if (this.handle) {
      await this.scan(this.handle, this.root.dir, "");
    }
  }

  async refresh(): Promise<void> {
    for (const tracked of this.tracked.values()) {
      if (!tracked.handle) {
        continue;
      }
      let file: globalThis.File;
      try {
        file = await tracked.handle.getFile();
      } catch {
        continue;
      }
      if (file.lastModified === tracked.modified) {
        continue;
      }
      const data = new Uint8Array(await file.arrayBuffer());
      const inode = new File(data);
      tracked.parent.contents.set(tracked.name, inode);
      tracked.inode = inode;
      tracked.data = inode.data;
      tracked.modified = file.lastModified;
    }
  }

  async flush(): Promise<void> {
    const changed: [string, Directory, string, File][] = [];
    this.collect(this.root.dir, "", changed);
    for (const [path, parent, name, inode] of changed) {
      const tracked = this.tracked.get(path);
      if (tracked && tracked.inode === inode && tracked.data === inode.data) {
        continue;
      }
      const handle = tracked?.handle ?? (await this.fileHandle(path));
      let modified = Date.now();
      if (handle) {
        const writable = await handle.createWritable();
        await writable.write(new Uint8Array(inode.data));
        await writable.close();
        modified = (await handle.getFile()).lastModified;
      }
      this.track(path, parent, name, inode.data, handle, modified, inode);
    }
  }

  private collect(
    directory: Directory,
    prefix: string,
    out: [string, Directory, string, File][],
  ): void {
    for (const [name, entry] of directory.contents) {
      const path = join(prefix, name);
      if (entry instanceof Directory) {
        this.collect(entry, path, out);
      } else if (entry instanceof File && !name.endsWith(TEMPORARY_SUFFIX)) {
        const tracked = this.tracked.get(path);
        if (!tracked || tracked.inode !== entry || tracked.data !== entry.data) {
          out.push([path, directory, name, entry]);
        }
      }
    }
  }

  private async fileHandle(path: string): Promise<FileSystemFileHandle | null> {
    if (!this.handle) {
      return null;
    }
    const parts = path.split(SEPARATOR);
    const name = parts.pop();
    if (!name) {
      return null;
    }
    let directory = this.handle;
    for (const part of parts) {
      directory = await directory.getDirectoryHandle(part, { create: true });
    }
    return directory.getFileHandle(name, { create: true });
  }

  private track(
    path: string,
    parent: Directory,
    name: string,
    data: Uint8Array,
    handle: FileSystemFileHandle | null,
    modified: number,
    existing?: File,
  ): void {
    const inode = existing ?? new File(data);
    if (!existing) {
      parent.contents.set(name, inode);
    }
    this.tracked.set(path, { parent, name, inode, data: inode.data, handle, modified });
  }

  private async scan(
    handle: FileSystemDirectoryHandle,
    directory: Directory,
    prefix: string,
  ): Promise<void> {
    for await (const entry of handle.values()) {
      const path = join(prefix, entry.name);
      if (entry.kind === "directory") {
        if (skipDirectory(entry.name)) {
          continue;
        }
        const existing = directory.contents.get(entry.name);
        const child =
          existing instanceof Directory ? existing : new Directory(new Map<string, Inode>());
        if (!(existing instanceof Directory)) {
          directory.contents.set(entry.name, child);
        }
        await this.scan(entry, child, path);
      } else if (!this.tracked.has(path)) {
        const fileHandle = entry;
        const file = await fileHandle.getFile();
        if (file.size > MAX_FILE_BYTES) {
          continue;
        }
        const data = new Uint8Array(await file.arrayBuffer());
        this.track(path, directory, entry.name, data, fileHandle, file.lastModified);
      }
    }
  }
}
