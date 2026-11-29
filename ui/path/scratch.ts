import { LIBRARIES, type Library } from "../shared/libraries";
import type { SiteControls } from "../shared/site/host";
import type { FromPath, ScratchState } from "./protocol";

const [FIRST_LIBRARY] = LIBRARIES;

export class HostScratch implements SiteControls {
  readonly kept = "VSCode keeps it outside your project.";
  private state: ScratchState | null = null;

  constructor(private readonly post: (message: FromPath) => void) {}

  get open(): boolean {
    return this.state !== null;
  }

  get library(): Library {
    return this.state?.library ?? FIRST_LIBRARY.name;
  }

  set(state: ScratchState | null): void {
    this.state = state;
  }

  code(): string {
    return this.state?.code ?? "";
  }

  paste(text: string): void {
    this.post({ type: "paste", code: text });
  }

  switchLibrary(library: Library): void {
    this.post({ type: "library", library });
  }
}
