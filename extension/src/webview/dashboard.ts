/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import {
  type CrashView,
  type DashboardState,
  type DeviceView,
  HOT_LIMIT,
  type ProjectView,
  ROBOT_NAME_LIMIT,
  TEAM_NUMBER_LIMIT,
} from "../os/protocol";
import { ago, button, bytes, type Child, h, icon, iconButton, listen, mount, run } from "./dom";

const HOT_WARNING = 0.9;
const PERCENT = 100;
const INLINE_INPUT = "inline-input";

let current: DashboardState | undefined;

function row(label: string, ...value: Child[]): HTMLElement {
  return h(
    "div",
    { class: "row" },
    h("span", { class: "row-label" }, label),
    h("span", { class: "row-value" }, ...value),
  );
}

function muted(text: string): HTMLElement {
  return h("span", { class: "muted" }, text);
}

function sizeText(build: NonNullable<ProjectView["build"]>): Child[] {
  if (build.hot === undefined) {
    return [build.monolith === undefined ? muted("unknown") : bytes(build.monolith)];
  }
  const share = build.hot / HOT_LIMIT;
  const hot = `hot ${bytes(build.hot)}`;
  return [
    share >= HOT_WARNING
      ? h(
          "span",
          {
            class: "warning",
            title: `${String(Math.round(share * PERCENT))}% of the 8 MiB hot limit`,
          },
          icon("warning"),
          ` ${hot}`,
        )
      : hot,
    build.cold === undefined ? null : `, cold ${bytes(build.cold)}`,
  ];
}

function buildRows(project: ProjectView): HTMLElement[] {
  const build = project.build;
  if (!build) {
    return [row("Built", muted("not yet"))];
  }
  return [row("Built", ago(build.built)), row("Size", ...sizeText(build))];
}

function projectList(state: DashboardState): Child {
  if (state.projects.length < 2) {
    return null;
  }
  return h(
    "div",
    { class: "list" },
    ...state.projects.map((project) => {
      const active = project.root === state.active;
      return h(
        "div",
        {
          class: `item selectable${active ? " selected" : ""}`,
          title: project.root,
          onClick: () => {
            run("bromine.selectProject", project.root);
          },
        },
        icon(active ? "circle-filled" : "circle-outline"),
        h("span", { class: "item-label" }, project.name),
        h("span", { class: "item-description" }, project.folder),
      );
    }),
  );
}

function noProject(): HTMLElement[] {
  return [
    h("p", { class: "empty" }, "Create or open a project."),
    button(
      "New Project",
      "new-folder",
      () => {
        run("bromine.newProject");
      },
      { primary: true, class: "wide" },
    ),
    button(
      "Open Folder",
      "folder-opened",
      () => {
        run("bromine.openFolder");
      },
      { class: "wide" },
    ),
  ];
}

function projectPart(state: DashboardState): Child[] {
  const active =
    state.projects.find((project) => project.root === state.active) ?? state.projects[0];
  if (!active) {
    return noProject();
  }
  const busy = state.busy !== undefined;
  const action = (label: string, iconName: string, command: string): HTMLButtonElement =>
    button(
      label,
      iconName,
      () => {
        run(command);
      },
      { disabled: busy },
    );
  return [
    projectList(state) ??
      h(
        "div",
        { class: "card-header" },
        icon("project"),
        h("span", { class: "card-title", title: active.root }, active.name),
      ),
    busy
      ? button(
          "Cancel",
          "close",
          () => {
            run("bromine.cancel");
          },
          { class: "wide" },
        )
      : button(
          "Build & Upload",
          "cloud-upload",
          () => {
            run("bromine.buildUpload");
          },
          { primary: true, class: "wide" },
        ),
    h(
      "div",
      { class: "button-row columns-3" },
      action("Build", "tools", "bromine.build"),
      action("Upload", "arrow-up", "bromine.upload"),
      action("Clean", "clear-all", "bromine.clean"),
    ),
    h(
      "div",
      { class: "button-row columns-2" },
      action("Run", "play", "bromine.run"),
      action("Stop", "debug-stop", "bromine.stop"),
    ),
    h(
      "div",
      { class: "button-row columns-3" },
      action("Run Sim", "vm-running", "bromine.sim.run"),
      action("Sim in Scope", "pulse", "bromine.sim.scope"),
      action("Debug Sim", "debug-alt", "bromine.sim.debug"),
    ),
    h(
      "div",
      { class: "button-row columns-2" },
      action("Path", "milestone", "bromine.path.open"),
      action("Scope", "pulse", "bromine.scope.open"),
    ),
    h("div", { class: "rows" }, ...buildRows(active)),
  ];
}

function programRow(device: DeviceView, program: DeviceView["programs"][number]): HTMLElement {
  const name = program.name || `slot_${String(program.slot)}.bin`;
  const ref = { port: device.port, slot: program.slot };
  return h(
    "div",
    { class: "item", title: [name, program.date].filter(Boolean).join("\n") },
    h("span", { class: "slot" }, String(program.slot)),
    h("span", { class: "item-label" }, name),
    h("span", { class: "item-description" }, bytes(program.size)),
    h(
      "span",
      { class: "item-actions" },
      iconButton("play", "Run", () => {
        run("bromine.run", ref);
      }),
      iconButton("trash", "Remove", () => {
        run("bromine.removeProgram", ref);
      }),
    ),
  );
}

function editing(): boolean {
  return document.activeElement?.classList.contains(INLINE_INPUT) === true;
}

function inlineInput(
  device: DeviceView,
  command: string,
  value: string | undefined,
  limit: number,
): HTMLInputElement {
  const saved = value ?? "";
  const input = h("input", {
    class: INLINE_INPUT,
    attrs: {
      type: "text",
      spellcheck: "false",
      maxlength: String(limit),
      placeholder: "not set",
      "aria-label": command === "bromine.setTeamNumber" ? "Team number" : "Robot name",
    },
  });
  input.value = saved;
  let cancelled = false;
  input.addEventListener("keydown", (event) => {
    if (event.key === "Enter") {
      input.blur();
    } else if (event.key === "Escape") {
      cancelled = true;
      input.blur();
    }
  });
  input.addEventListener("blur", () => {
    const next = input.value.trim();
    if (cancelled || !next || next === saved) {
      input.value = saved;
    } else {
      run(command, { port: device.port, value: next });
    }
    cancelled = false;
    render();
  });
  return input;
}

function deviceBody(device: DeviceView): Child[] {
  if (device.loading) {
    return [h("div", { class: "empty" }, icon("loading", "codicon-modifier-spin"), " Loading")];
  }
  if (device.error) {
    return [h("div", { class: "error" }, icon("warning"), ` ${device.error}`)];
  }
  return [
    h(
      "div",
      { class: "rows" },
      row("VEXos", device.vexos ?? muted("unknown")),
      row("Team", inlineInput(device, "bromine.setTeamNumber", device.team, TEAM_NUMBER_LIMIT)),
      row("Robot", inlineInput(device, "bromine.setRobotName", device.robot, ROBOT_NAME_LIMIT)),
    ),
    h("div", { class: "subheader" }, h("span", {}, "Programs")),
    ...device.programs.map((program) => programRow(device, program)),
    device.programs.length === 0 ? h("div", { class: "empty" }, "None") : null,
  ];
}

function deviceBlock(device: DeviceView, state: DashboardState): HTMLElement {
  const ref = { port: device.port };
  const busy = state.busy !== undefined;
  return h(
    "div",
    { class: "device" },
    h(
      "div",
      { class: "card-header" },
      icon(device.controller ? "game" : "circuit-board"),
      h("span", { class: "card-title" }, device.controller ? "Controller" : "Brain"),
      muted(device.port),
    ),
    ...deviceBody(device),
    h(
      "div",
      { class: "button-row" },
      button("Terminal", "terminal", () => {
        run("bromine.terminal");
      }),
      button("Scope", "pulse", () => {
        run("bromine.scope.brain");
      }),
      button(
        "Screenshot",
        "device-camera",
        () => {
          run("bromine.capture", ref);
        },
        { disabled: busy },
      ),
      state.projects.length > 0 && state.devices.length > 1
        ? button(
            "Upload Here",
            "arrow-up",
            () => {
              run("bromine.upload", ref);
            },
            { disabled: busy },
          )
        : null,
    ),
  );
}

function devicePart(state: DashboardState): Child[] {
  if (state.devices.length === 0) {
    return [h("p", { class: "empty" }, "Nothing connected; plug in a brain or a controller.")];
  }
  return state.devices.map((device) => deviceBlock(device, state));
}

function crashItem(crash: CrashView): HTMLElement {
  const meta = [crash.task, crash.project, ago(crash.time)].filter(Boolean).join(", ");
  return h(
    "div",
    { class: "crash" },
    h("div", { class: "crash-title" }, icon("error"), h("span", {}, crash.title)),
    h("div", { class: "muted crash-meta" }, meta),
    crash.addresses.length
      ? h(
          "div",
          { class: "addresses" },
          ...crash.addresses.map((address) =>
            h(
              "button",
              {
                class: "address",
                title: "Go to source",
                onClick: () => {
                  run("bromine.revealAddress", address);
                },
              },
              icon("go-to-file"),
              address,
            ),
          ),
        )
      : null,
  );
}

function crashesPart(state: DashboardState): Child[] {
  return state.crashes.map(crashItem);
}

const PARTS: Readonly<Record<string, (state: DashboardState) => Child[]>> = {
  project: projectPart,
  device: devicePart,
  crashes: crashesPart,
};

const part = PARTS[document.body.dataset.part ?? ""] ?? projectPart;

function render(): void {
  const state = current;
  if (!state || editing()) {
    return;
  }
  const content = part(state).filter(
    (child): child is Node | string => child !== null && child !== undefined && child !== false,
  );
  mount([h("div", { class: "view-body" }, ...content)]);
}

listen((message) => {
  if (message.type === "dashboard") {
    current = message.state;
    render();
  }
});
