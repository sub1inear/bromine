import { button, h, iconButton } from "../shared/dom";
import type { RouteEntry, SourceFile } from "./protocol";

export interface RoutePickerEvents {
  readonly open: (file: string, name: string) => void;
  readonly create: (file: string, name: string) => void;
}

interface Current {
  readonly file: string;
  readonly name: string;
}

const KEY_SEPARATOR = "\n";
const ENTER_KEY = "Enter";
const ESCAPE_KEY = "Escape";
const NO_ROUTE_TEXT = "No route open";
const NO_ROUTES_TEXT = "No routes in this project";
const NAME_PLACEHOLDER = "Function name";

function key(file: string, name: string): string {
  return `${file}${KEY_SEPARATOR}${name}`;
}

function option(value: string, text: string): HTMLOptionElement {
  const element = h("option", {}, text);
  element.value = value;
  return element;
}

export class RoutePicker {
  readonly element: HTMLElement;
  readonly toolbar: HTMLElement;
  private readonly select: HTMLSelectElement;
  private readonly form: HTMLElement;
  private readonly name: HTMLInputElement;
  private readonly fileSelect: HTMLSelectElement;
  private readonly createButton: HTMLButtonElement;
  private routes: readonly RouteEntry[] = [];
  private files: readonly SourceFile[] = [];
  private current: Current | null = null;

  constructor(private readonly events: RoutePickerEvents) {
    this.select = h("select", { class: "dropdown route-select", title: "Route" });
    this.select.addEventListener("change", () => {
      const [file, name] = this.select.value.split(KEY_SEPARATOR);
      if (file !== undefined && name !== undefined) {
        this.events.open(file, name);
      }
    });
    this.name = h("input", {
      class: "input",
      attrs: { type: "text", placeholder: NAME_PLACEHOLDER, spellcheck: "false" },
    });
    this.name.addEventListener("input", () => {
      this.updateCreate();
    });
    this.name.addEventListener("keydown", (event) => {
      if (event.key === ENTER_KEY) {
        this.submit();
      } else if (event.key === ESCAPE_KEY) {
        this.closeForm();
      }
    });
    this.fileSelect = h("select", { class: "dropdown", title: "File" });
    this.createButton = button(
      "Create",
      undefined,
      () => {
        this.submit();
      },
      { primary: true, class: "small" },
    );
    this.form = h(
      "div",
      { class: "path-toolbar hidden" },
      this.name,
      this.fileSelect,
      this.createButton,
      iconButton("close", "Cancel", () => {
        this.closeForm();
      }),
    );
    this.toolbar = h(
      "div",
      { class: "path-toolbar" },
      this.select,
      iconButton("add", "New route", () => {
        this.openForm();
      }),
    );
    this.element = h("div", { class: "path-toolbars" }, this.toolbar, this.form);
    this.render();
  }

  setRoutes(routes: readonly RouteEntry[], files: readonly SourceFile[]): void {
    this.routes = routes;
    this.files = files;
    this.render();
  }

  setCurrent(file: string, name: string): void {
    this.current = { file, name };
    this.render();
  }

  private render(): void {
    const options: HTMLElement[] = [];
    const groups = new Map<string, HTMLOptGroupElement>();
    const current = this.current;
    const listed =
      current !== null &&
      this.routes.some((route) => route.file === current.file && route.name === current.name);
    if (!current) {
      options.push(option("", this.routes.length > 0 ? NO_ROUTE_TEXT : NO_ROUTES_TEXT));
    } else if (!listed) {
      options.push(option(key(current.file, current.name), current.name));
    }
    for (const route of this.routes) {
      let group = groups.get(route.file);
      if (!group) {
        group = h("optgroup", { attrs: { label: route.label } });
        groups.set(route.file, group);
        options.push(group);
      }
      group.append(option(key(route.file, route.name), route.name));
    }
    this.select.replaceChildren(...options);
    this.select.value = current ? key(current.file, current.name) : "";
    this.renderFiles();
  }

  private renderFiles(): void {
    const chosen = this.fileSelect.value;
    this.fileSelect.replaceChildren(...this.files.map((file) => option(file.file, file.label)));
    const preferred = [chosen, this.current?.file, this.routes[0]?.file].find(
      (file) => file !== undefined && this.files.some((source) => source.file === file),
    );
    if (preferred !== undefined) {
      this.fileSelect.value = preferred;
    }
    this.updateCreate();
  }

  private updateCreate(): void {
    this.createButton.disabled = this.name.value.trim() === "" || this.fileSelect.value === "";
  }

  private openForm(): void {
    this.form.classList.remove("hidden");
    this.renderFiles();
    this.name.focus();
  }

  private closeForm(): void {
    this.form.classList.add("hidden");
    this.name.value = "";
    this.updateCreate();
  }

  private submit(): void {
    const name = this.name.value.trim();
    const file = this.fileSelect.value;
    if (name === "" || file === "") {
      return;
    }
    this.events.create(file, name);
    this.closeForm();
  }
}
