/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import {
  type CatalogEntry,
  type CatalogState,
  type CatalogVersion,
  isBromine,
  KERNEL,
  LOCAL_ORIGIN,
  originLabel,
} from "../os/protocol";
import { button, h, icon, listen, run, save, saved, send } from "./dom";

type Filter = "all" | "installed" | "updates";

const FILTERS: readonly { readonly id: Filter; readonly label: string }[] = [
  { id: "all", label: "All" },
  { id: "installed", label: "Installed" },
  { id: "updates", label: "Updates" },
];

let current: CatalogState | undefined;
let query = saved<string>("query", "");
let filter = saved<Filter>("filter", "all");
let expanded = saved<string>("expanded", "");
const picked = new Map<string, number>();

const search = h("input", {
  class: "search",
  attrs: {
    type: "search",
    placeholder: "Search templates",
    "aria-label": "Search templates",
    spellcheck: "false",
  },
});
search.value = query;
const chips = h("div", { class: "chips" });
const list = h("div", { class: "catalog" });

function newest(entry: CatalogEntry): CatalogVersion | undefined {
  const installed = entry.installed;
  if (!installed?.origin) {
    return entry.versions[0];
  }
  const related = entry.versions.find((version) =>
    installed.origin === LOCAL_ORIGIN
      ? isBromine(version) === isBromine(installed)
      : version.origin === installed.origin,
  );
  return related ?? entry.versions[0];
}

function hasUpdate(entry: CatalogEntry): boolean {
  const latest = newest(entry);
  return (
    entry.installed !== undefined &&
    latest !== undefined &&
    latest.version !== entry.installed.version
  );
}

function matches(entry: CatalogEntry): boolean {
  const text = query.trim().toLowerCase();
  if (text && !`${entry.name} ${entry.description ?? ""}`.toLowerCase().includes(text)) {
    return false;
  }
  switch (filter) {
    case "installed":
      return entry.installed !== undefined;
    case "updates":
      return hasUpdate(entry);
    default:
      return true;
  }
}

function install(entry: CatalogEntry, version: CatalogVersion): void {
  run("bromine.installTemplate", {
    name: entry.name,
    version: version.version,
    origin: version.origin,
  });
}

function isInstalled(entry: CatalogEntry, version: CatalogVersion | undefined): boolean {
  return (
    version !== undefined &&
    entry.installed?.version === version.version &&
    entry.installed.origin === version.origin
  );
}

function switching(entry: CatalogEntry): boolean {
  return entry.name === KERNEL && entry.installed !== undefined && !isBromine(entry.installed);
}

function pickedVersion(entry: CatalogEntry): CatalogVersion | undefined {
  const index = picked.get(entry.name);
  if (index !== undefined) {
    return entry.versions[index];
  }
  return entry.versions.find((version) => isInstalled(entry, version)) ?? newest(entry);
}

function target(entry: CatalogEntry, open: boolean): CatalogVersion | undefined {
  if (open) {
    return pickedVersion(entry);
  }
  return entry.installed && !hasUpdate(entry) ? undefined : newest(entry);
}

function action(entry: CatalogEntry, state: CatalogState, open: boolean): HTMLElement | null {
  if (!state.project) {
    return null;
  }
  if (switching(entry)) {
    return button(
      "Switch to Bromine OS",
      undefined,
      () => {
        run("bromine.switchKernel");
      },
      { class: "small", title: "Switch to Bromine OS Kernel" },
    );
  }
  const version = target(entry, open);
  if (!version || isInstalled(entry, version)) {
    return entry.installed
      ? h("span", { class: "status installed", title: "Installed" }, icon("check"))
      : null;
  }
  const update = entry.installed !== undefined && version === newest(entry) && hasUpdate(entry);
  return button(
    update ? "Update" : "Install",
    undefined,
    () => {
      install(entry, version);
    },
    {
      primary: true,
      class: "small",
      title: `${update ? "Update to" : "Install"} ${version.version}`,
    },
  );
}

function details(entry: CatalogEntry): HTMLElement {
  const select = h("select", { class: "dropdown", attrs: { "aria-label": "Version" } });
  const chosen = pickedVersion(entry);
  entry.versions.forEach((version, index) => {
    const label = [version.version, originLabel(version.origin), version.cached ? "downloaded" : ""]
      .filter(Boolean)
      .join(" · ");
    const option = h("option", { attrs: { value: String(index) } }, label);
    option.selected = version === chosen;
    select.append(option);
  });
  select.addEventListener("change", () => {
    picked.set(entry.name, Number(select.value));
    render();
  });
  return h(
    "div",
    { class: "catalog-details" },
    switching(entry) ? null : h("div", { class: "version-row" }, select),
    h(
      "div",
      { class: "button-row" },
      entry.installed
        ? button("Remove", "trash", () => {
            run("bromine.uninstallTemplate", { name: entry.name });
          })
        : null,
      entry.homepage
        ? button("Homepage", "link-external", () => {
            send({ type: "open", url: entry.homepage ?? "" });
          })
        : null,
    ),
  );
}

function card(entry: CatalogEntry, state: CatalogState): HTMLElement {
  const latest = newest(entry);
  const open = expanded === entry.name;
  return h(
    "div",
    {
      class: `catalog-item${open ? " open" : ""}`,
      onClick: () => {
        expanded = open ? "" : entry.name;
        save("expanded", expanded);
        picked.delete(entry.name);
        render();
      },
    },
    h(
      "div",
      { class: "catalog-main" },
      h(
        "div",
        { class: "catalog-icon" },
        entry.logo
          ? h("img", { attrs: { src: entry.logo, alt: "" } })
          : icon(entry.name === KERNEL ? "chip" : "package"),
      ),
      h(
        "div",
        { class: "catalog-text" },
        h(
          "div",
          { class: "catalog-name" },
          h("span", {}, entry.name),
          h("span", { class: "muted" }, entry.installed?.version ?? latest?.version ?? ""),
        ),
        entry.description ? h("div", { class: "catalog-description" }, entry.description) : null,
      ),
      action(entry, state, open),
    ),
    open ? expandedArea(entry) : null,
  );
}

function expandedArea(entry: CatalogEntry): HTMLElement {
  const area = h("div", { class: "catalog-expanded" }, details(entry));
  area.addEventListener("click", (event) => {
    event.stopPropagation();
  });
  return area;
}

function render(): void {
  const state = current;
  chips.replaceChildren(
    ...FILTERS.map((item) =>
      h(
        "button",
        {
          class: `chip${filter === item.id ? " selected" : ""}`,
          onClick: () => {
            filter = item.id;
            save("filter", filter);
            render();
          },
        },
        item.label,
      ),
    ),
  );
  if (!state) {
    list.replaceChildren(
      h("div", { class: "empty" }, icon("loading", "codicon-modifier-spin"), " Loading templates"),
    );
    return;
  }
  const notes: (HTMLElement | null)[] = [
    state.loading
      ? h("div", { class: "empty" }, icon("loading", "codicon-modifier-spin"), " Loading templates")
      : null,
    state.error
      ? h("div", { class: "error" }, icon("warning"), ` Couldn't load templates: ${state.error}`)
      : null,
    state.project ? null : h("div", { class: "empty" }, "No project open."),
  ];
  const entries = state.entries.filter(matches);
  const empty =
    !state.loading && !state.error && entries.length === 0
      ? h(
          "div",
          { class: "empty" },
          state.entries.length ? "No matches" : `No ${state.target} templates found`,
        )
      : null;
  list.replaceChildren(
    ...notes.filter((note): note is HTMLElement => note !== null),
    ...entries.map((entry) => card(entry, state)),
    ...(empty ? [empty] : []),
  );
}

search.addEventListener("input", () => {
  query = search.value;
  save("query", query);
  render();
});

const root = document.getElementById("root");
root?.replaceChildren(h("div", { class: "catalog-header" }, search), chips, list);
render();

listen((message) => {
  if (message.type === "catalog") {
    current = message.state;
    render();
  }
});
