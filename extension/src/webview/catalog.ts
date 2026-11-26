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
  originLabel,
} from "../protocol";
import { button, h, icon, iconButton, listen, run, save, saved } from "./dom";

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
  if (installed?.origin) {
    return (
      entry.versions.find((version) => version.origin === installed.origin) ?? entry.versions[0]
    );
  }
  return entry.versions[0];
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

function action(entry: CatalogEntry, state: CatalogState): HTMLElement | null {
  const latest = newest(entry);
  if (!latest || !state.project) {
    return null;
  }
  if (!entry.installed) {
    return button(
      "Install",
      undefined,
      () => {
        install(entry, latest);
      },
      { primary: true, class: "small" },
    );
  }
  if (entry.name === KERNEL && !isBromine(entry.installed)) {
    return button(
      "Switch",
      undefined,
      () => {
        run("bromine.switchKernel");
      },
      { primary: true, class: "small", title: "Switch to the Bromine kernel" },
    );
  }
  if (hasUpdate(entry)) {
    return button(
      "Update",
      undefined,
      () => {
        install(entry, latest);
      },
      { primary: true, class: "small", title: `Update to ${latest.version}` },
    );
  }
  return h("span", { class: "installed", title: "Installed" }, icon("check"));
}

function details(entry: CatalogEntry, state: CatalogState): HTMLElement {
  const select = h("select", { class: "dropdown", attrs: { "aria-label": "Version" } });
  entry.versions.forEach((version, index) => {
    const label = [version.version, originLabel(version.origin), version.cached ? "downloaded" : ""]
      .filter(Boolean)
      .join(" · ");
    const option = h("option", { attrs: { value: String(index) } }, label);
    if (entry.installed?.version === version.version && entry.installed.origin === version.origin) {
      option.selected = true;
    }
    select.append(option);
  });
  const chosen = (): CatalogVersion | undefined => entry.versions[Number(select.value)];
  return h(
    "div",
    { class: "catalog-details" },
    entry.installed
      ? h(
          "div",
          { class: "muted" },
          `Installed: ${entry.installed.version} ${originLabel(entry.installed.origin)}`.trim(),
        )
      : null,
    h("div", { class: "version-row" }, select),
    h(
      "div",
      { class: "button-row" },
      button(
        entry.installed ? "Install This Version" : "Install",
        "cloud-download",
        () => {
          const version = chosen();
          if (version) {
            install(entry, version);
          }
        },
        { primary: true, disabled: !state.project },
      ),
      entry.installed
        ? button("Remove", "trash", () => {
            run("bromine.uninstallTemplate", { name: entry.name });
          })
        : null,
    ),
    entry.homepage
      ? h(
          "a",
          { class: "link", attrs: { href: entry.homepage } },
          icon("link-external"),
          " Homepage",
        )
      : null,
  );
}

function card(entry: CatalogEntry, state: CatalogState): HTMLElement {
  const latest = newest(entry);
  const open = expanded === entry.name;
  const origins = [...new Set(entry.versions.map((version) => originLabel(version.origin)))].join(
    ", ",
  );
  return h(
    "div",
    {
      class: `catalog-item${open ? " open" : ""}`,
      onClick: () => {
        expanded = open ? "" : entry.name;
        save("expanded", expanded);
        render();
      },
    },
    h(
      "div",
      { class: "catalog-main" },
      h("div", { class: "catalog-icon" }, icon(entry.name === KERNEL ? "chip" : "package")),
      h(
        "div",
        { class: "catalog-text" },
        h(
          "div",
          { class: "catalog-name" },
          h("span", {}, entry.name),
          latest ? h("span", { class: "muted" }, latest.version) : null,
        ),
        entry.description ? h("div", { class: "catalog-description" }, entry.description) : null,
        h("div", { class: "catalog-origin muted" }, origins),
      ),
      action(entry, state),
    ),
    open ? expandedArea(entry, state) : null,
  );
}

function expandedArea(entry: CatalogEntry, state: CatalogState): HTMLElement {
  const area = h("div", { class: "catalog-expanded" }, details(entry, state));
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
      ? h("div", { class: "error" }, icon("warning"), ` Couldn't list templates: ${state.error}`)
      : null,
    state.project ? null : h("div", { class: "empty" }, "Open a project to install templates."),
  ];
  const entries = state.entries.filter(matches);
  const empty =
    !state.loading && !state.error && entries.length === 0
      ? h(
          "div",
          { class: "empty" },
          state.entries.length ? "Nothing matches." : `No ${state.target} templates found.`,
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
root?.replaceChildren(
  h(
    "div",
    { class: "catalog-header" },
    search,
    iconButton("refresh", "Refresh from depots", () => {
      run("bromine.refreshTemplates");
    }),
    iconButton("add", "Add a depot", () => {
      run("bromine.addDepot");
    }),
  ),
  chips,
  list,
);
render();

listen((message) => {
  if (message.type === "catalog") {
    current = message.state;
    render();
  }
});
