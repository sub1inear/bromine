import { Directory, File, type Inode, PreopenDirectory } from "@bjorn3/browser_wasi_shim";

export const PROJECT_ROOT = "/project";
export const ROUTE_FILE = `${PROJECT_ROOT}/src/routes.cpp`;
export const LIBRARIES = [
  { name: "bromine", label: "bromine-lib" },
  { name: "lemlib", label: "LemLib" },
  { name: "ez", label: "EZ-Template" },
] as const;

export type Library = (typeof LIBRARIES)[number]["name"];

const SOURCE_DIR = "src";
const FILE_NAME = "routes.cpp";
const CODE_KEY = "bromine.site.code";
const LIBRARY_KEY = "bromine.site.library";
const DEFAULT_LIBRARY: Library = "lemlib";

function storedLibrary(): Library {
  const stored = localStorage.getItem(LIBRARY_KEY);
  return LIBRARIES.find((library) => library.name === stored)?.name ?? DEFAULT_LIBRARY;
}

export class Workspace {
  readonly root: PreopenDirectory;
  readonly library: Library;
  private readonly source: Directory;
  private saved: string;

  constructor() {
    this.library = storedLibrary();
    this.saved = localStorage.getItem(CODE_KEY) ?? "";
    this.source = new Directory(
      new Map<string, Inode>([[FILE_NAME, new File(new TextEncoder().encode(this.saved))]]),
    );
    this.root = new PreopenDirectory(
      PROJECT_ROOT,
      new Map<string, Inode>([[SOURCE_DIR, this.source]]),
    );
  }

  get empty(): boolean {
    return this.code().trim() === "";
  }

  code(): string {
    const file = this.source.contents.get(FILE_NAME);
    return file instanceof File ? new TextDecoder().decode(file.data) : "";
  }

  replace(text: string): void {
    this.source.contents.set(FILE_NAME, new File(new TextEncoder().encode(text)));
    this.save();
  }

  save(): void {
    const text = this.code();
    if (text !== this.saved) {
      this.saved = text;
      localStorage.setItem(CODE_KEY, text);
    }
  }

  static switchLibrary(library: Library): void {
    localStorage.setItem(LIBRARY_KEY, library);
    localStorage.setItem(CODE_KEY, "");
  }

  static onExternalChange(listener: () => void): void {
    window.addEventListener("storage", (event) => {
      if (event.key === CODE_KEY) {
        listener();
      }
    });
  }

  reload(): void {
    const text = localStorage.getItem(CODE_KEY) ?? "";
    if (text !== this.code()) {
      this.saved = text;
      this.source.contents.set(FILE_NAME, new File(new TextEncoder().encode(text)));
    }
  }
}
