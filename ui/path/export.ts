import { button, h, iconButton } from "../shared/dom";
import type { ExportResult, ExportTarget } from "./protocol";

export interface ExportPanelEvents {
  readonly export: (to: string) => void;
  readonly insert: (code: string) => void;
  readonly choose: (to: string) => void;
}

export interface Exported extends ExportResult {
  readonly to: string;
  readonly insert: boolean;
}

const MIN_ROWS = 2;
const MAX_ROWS = 14;
const COPIED_TEXT = "Copied";
const COPY_FAILED_TEXT = "Copy failed, so the code is selected for you to copy";

function unconvertedText(segments: readonly number[]): string {
  if (segments.length === 0) {
    return "";
  }
  const list = segments.join(", ");
  return segments.length === 1
    ? `Segment ${list} has no matching call and is copied unchanged`
    : `Segments ${list} have no matching call and are copied unchanged`;
}

export class ExportPanel {
  readonly element: HTMLElement;
  readonly toggle: HTMLButtonElement;
  private readonly select: HTMLSelectElement;
  private readonly code: HTMLTextAreaElement;
  private readonly note: HTMLElement;
  private readonly insertButton: HTMLButtonElement;
  private shown = false;

  constructor(
    private readonly events: ExportPanelEvents,
    private chosen: string | null,
  ) {
    this.toggle = iconButton("export", "Export code", () => {
      this.setShown(!this.shown);
    });
    this.select = h("select", { class: "dropdown", title: "Library or template" });
    this.select.addEventListener("change", () => {
      this.chosen = this.select.value;
      this.events.choose(this.chosen);
      this.refresh();
    });
    this.code = h("textarea", {
      class: "input export-code",
      attrs: { readonly: "", spellcheck: "false", wrap: "off" },
    });
    this.note = h("span", { class: "muted export-note" });
    this.insertButton = button(
      "Insert at Cursor",
      undefined,
      () => {
        this.events.insert(this.code.value);
      },
      { class: "small hidden" },
    );
    const copyButton = button(
      "Copy",
      undefined,
      () => {
        this.copy();
      },
      { primary: true, class: "small" },
    );
    this.element = h(
      "div",
      { class: "export-panel hidden" },
      h(
        "div",
        { class: "path-toolbar" },
        this.select,
        copyButton,
        this.insertButton,
        this.note,
        iconButton("close", "Close", () => {
          this.setShown(false);
        }),
      ),
      this.code,
    );
  }

  setTargets(targets: readonly ExportTarget[]): void {
    const previous = this.select.value;
    this.select.replaceChildren(
      ...targets.map((target) => {
        const element = h("option", {}, target.label);
        element.value = target.to;
        return element;
      }),
    );
    const preferred = [this.chosen, previous, targets[0]?.to].find((to) =>
      targets.some((target) => target.to === to),
    );
    if (preferred !== undefined && preferred !== null) {
      this.select.value = preferred;
    }
    if (this.select.value !== previous) {
      this.refresh();
    }
  }

  refresh(): void {
    if (this.shown && this.select.value !== "") {
      this.events.export(this.select.value);
    }
  }

  show(exported: Exported): void {
    if (!this.shown || exported.to !== this.select.value) {
      return;
    }
    this.code.value = exported.code;
    const rows = exported.code.split("\n").length;
    this.code.rows = Math.min(Math.max(rows, MIN_ROWS), MAX_ROWS);
    this.note.textContent = unconvertedText(exported.unconverted);
    this.insertButton.classList.toggle("hidden", !exported.insert);
  }

  private setShown(shown: boolean): void {
    this.shown = shown;
    this.element.classList.toggle("hidden", !shown);
    this.toggle.classList.toggle("active", shown);
    if (shown) {
      this.note.textContent = "";
      this.refresh();
    }
  }

  private copy(): void {
    navigator.clipboard.writeText(this.code.value).then(
      () => {
        this.note.textContent = COPIED_TEXT;
      },
      () => {
        this.code.select();
        this.note.textContent = COPY_FAILED_TEXT;
      },
    );
  }
}
