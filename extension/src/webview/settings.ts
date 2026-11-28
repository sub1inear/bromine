/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import {
  AFTER_UPLOAD,
  type AfterUpload,
  ICONS,
  type ProjectField,
  type ProjectSettings,
  SLOTS,
} from "../os/protocol";
import { button, h, listen, run, send } from "./dom";

const TEXT_DELAY = 500;
const AFTER_LABELS: Readonly<Record<AfterUpload, string>> = {
  screen: "Display Program Screen",
  run: "Run Program",
  none: "Do Nothing",
};

function iconLabel(name: string): string {
  return name === "pros" ? name.toUpperCase() : name.charAt(0).toUpperCase() + name.slice(1);
}

function setting(
  category: string,
  label: string,
  description: string,
  control: HTMLElement,
): HTMLElement {
  return h(
    "div",
    { class: "setting" },
    h(
      "div",
      { class: "setting-title" },
      h("span", { class: "setting-category" }, `${category}: `),
      label,
    ),
    h("div", { class: "setting-description" }, description),
    h("div", { class: "setting-control" }, control),
  );
}

function textInput(field: ProjectField): HTMLInputElement {
  const input = h("input", { class: "input", attrs: { type: "text", spellcheck: "false" } });
  let timer: ReturnType<typeof setTimeout> | undefined;
  let last = "";
  const commit = (): void => {
    clearTimeout(timer);
    if (input.value !== last) {
      last = input.value;
      send({ type: "set", field, value: input.value });
    }
  };
  input.addEventListener("input", () => {
    clearTimeout(timer);
    timer = setTimeout(commit, TEXT_DELAY);
  });
  input.addEventListener("change", commit);
  input.addEventListener("focus", () => {
    last = input.value;
  });
  return input;
}

function selectInput(
  field: ProjectField,
  options: readonly (readonly [string, string])[],
): HTMLSelectElement {
  const select = h("select", { class: "dropdown" });
  for (const [value, label] of options) {
    select.append(h("option", { attrs: { value } }, label));
  }
  select.addEventListener("change", () => {
    send({ type: "set", field, value: field === "slot" ? Number(select.value) : select.value });
  });
  return select;
}

const name = textInput("name");
const description = textInput("description");
const slot = selectInput(
  "slot",
  SLOTS.map((value) => [String(value), String(value)] as const),
);
const iconSelect = selectInput(
  "icon",
  ICONS.map((value) => [value, iconLabel(value)] as const),
);
const after = selectInput(
  "after",
  AFTER_UPLOAD.map((value) => [value, AFTER_LABELS[value]] as const),
);
const error = h("div", { class: "error hidden" });

function assign(element: HTMLInputElement | HTMLSelectElement, value: string): void {
  if (document.activeElement !== element && element.value !== value) {
    element.value = value;
  }
}

function update(settings: ProjectSettings): void {
  error.textContent = settings.error ?? "";
  error.classList.toggle("hidden", settings.error === undefined);
  assign(name, settings.name);
  assign(description, settings.description);
  assign(slot, String(settings.slot));
  assign(iconSelect, settings.icon);
  assign(after, settings.after);
}

document.getElementById("root")?.replaceChildren(
  h(
    "div",
    { class: "settings" },
    h(
      "div",
      { class: "settings-header" },
      h("h1", {}, "PROS Project Settings"),
      button("Open as JSON", "json", () => {
        run("bromine.openProjectText");
      }),
    ),
    error,
    setting(
      "Upload",
      "Project Name",
      "This shows as the program's name on the brain when uploaded.",
      name,
    ),
    setting(
      "Upload",
      "Project Description",
      "This shows as the program's description on the brain when uploaded.",
      description,
    ),
    setting(
      "Upload",
      "Program Slot",
      "Set the Program Slot number that this project will be uploaded into by default on the V5 brain.",
      slot,
    ),
    setting(
      "Upload",
      "Program Icon",
      "Set the Program Icon to be displayed on the V5 Brain.",
      iconSelect,
    ),
    setting(
      "Upload",
      "Action After Upload",
      "Set what the V5 Brain does after uploading the project.",
      after,
    ),
  ),
);

listen((message) => {
  if (message.type === "settings") {
    update(message.settings);
  }
});
