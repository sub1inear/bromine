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
  isBromine,
  KERNEL,
  originLabel,
  type ProjectView,
  type TemplateView,
} from "../protocol";
import {
  ago,
  button,
  bytes,
  type Child,
  h,
  icon,
  iconButton,
  listen,
  mount,
  run,
  section,
} from "./dom";

const HOT_WARNING = 0.9;
const PERCENT = 100;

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

function kernelCallout(project: ProjectView): Child {
  const kernel = project.kernel;
  if (!kernel || isBromine(kernel)) {
    return null;
  }
  return h(
    "div",
    { class: "callout" },
    h(
      "div",
      { class: "callout-text" },
      icon("info"),
      h("span", {}, `This project uses the ${originLabel(kernel.origin) || "PROS"} kernel.`),
    ),
    button(
      "Switch to Bromine Kernel",
      "arrow-swap",
      () => {
        run("bromine.switchKernel");
      },
      { primary: true, class: "wide" },
    ),
  );
}

function buildRow(project: ProjectView): HTMLElement {
  const build = project.build;
  if (!build) {
    return row("Built", muted("never"));
  }
  const size = build.hot ?? build.monolith;
  const parts: Child[] = [ago(build.built)];
  if (size !== undefined) {
    const share = build.hot === undefined ? 0 : build.hot / HOT_LIMIT;
    const text = bytes(size);
    parts.push(
      muted(", "),
      share >= HOT_WARNING
        ? h(
            "span",
            {
              class: "warning",
              title: `${String(Math.round(share * PERCENT))}% of the 8 MiB limit`,
            },
            icon("warning"),
            ` ${text}`,
          )
        : muted(text),
    );
  }
  return row("Built", ...parts);
}

function templateRow(template: TemplateView): HTMLElement {
  const isKernel = template.name === KERNEL;
  const origin = isKernel ? originLabel(template.origin) : "";
  return h(
    "div",
    { class: "item" },
    icon(isKernel ? "chip" : "package"),
    h("span", { class: "item-label" }, template.name),
    h("span", { class: "item-description" }, template.version, origin ? ` ${origin}` : null),
    template.upgrade
      ? h(
          "button",
          {
            class: "pill",
            title: `Update to ${template.upgrade}`,
            onClick: () => {
              run("bromine.installTemplate", {
                name: template.name,
                version: template.upgrade,
              });
            },
          },
          icon("arrow-up"),
          template.upgrade,
        )
      : null,
    h(
      "span",
      { class: "item-actions" },
      iconButton("trash", `Remove ${template.name}`, () => {
        run("bromine.uninstallTemplate", { name: template.name });
      }),
    ),
  );
}

function projectPicker(state: DashboardState, active: ProjectView): HTMLElement {
  if (state.projects.length < 2) {
    return h("span", { class: "card-title", title: active.root }, active.name);
  }
  const select = h("select", {
    class: "dropdown project-picker",
    attrs: { "aria-label": "Project" },
  });
  for (const project of state.projects) {
    const option = h(
      "option",
      { attrs: { value: project.root }, title: project.root },
      project.name === project.folder ? project.name : `${project.name} (${project.folder})`,
    );
    option.selected = project.root === active.root;
    select.append(option);
  }
  select.addEventListener("change", () => {
    run("bromine.selectProject", select.value);
  });
  return select;
}

function templateList(project: ProjectView, state: DashboardState): Child[] {
  const upgrades = project.templates.filter((template) => template.upgrade).length;
  return [
    h(
      "div",
      { class: "subheader" },
      h("span", {}, "Templates"),
      state.checking ? icon("loading", "codicon-modifier-spin muted") : null,
      h(
        "span",
        { class: "subheader-actions" },
        upgrades > 1
          ? iconButton("arrow-circle-up", "Update all", () => {
              run("bromine.upgradeProject");
            })
          : null,
        iconButton("refresh", "Check for updates", () => {
          run("bromine.checkUpgrades");
        }),
        iconButton("add", "Add a template", () => {
          run("bromine.templates.focus");
        }),
      ),
    ),
    ...project.templates.map(templateRow),
    project.templates.length === 0 ? h("div", { class: "empty" }, "None") : null,
  ];
}

function projectSection(state: DashboardState): HTMLElement {
  const active =
    state.projects.find((project) => project.root === state.active) ?? state.projects[0];
  if (!active) {
    return section(
      "project",
      "Project",
      undefined,
      [],
      h("p", { class: "empty" }, "Open a folder with a project.pros file, or create a project."),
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
    );
  }
  const busy = state.busy !== undefined;
  return section(
    "project",
    "Project",
    undefined,
    [],
    h(
      "div",
      { class: "card-header" },
      icon("project"),
      projectPicker(state, active),
      h(
        "span",
        { class: "card-actions" },
        iconButton("settings-gear", "Project settings", () => {
          run("bromine.projectSettings", active.root);
        }),
      ),
    ),
    kernelCallout(active),
    button(
      "Build & Upload",
      "cloud-upload",
      () => {
        run("bromine.buildUpload");
      },
      { primary: true, disabled: busy, class: "wide" },
    ),
    h(
      "div",
      { class: "button-row" },
      button(
        "Build",
        "tools",
        () => {
          run("bromine.build");
        },
        { disabled: busy },
      ),
      button(
        "Upload",
        "arrow-up",
        () => {
          run("bromine.upload");
        },
        { disabled: busy },
      ),
      button(
        "Run",
        "play",
        () => {
          run("bromine.run");
        },
        { disabled: busy },
      ),
      button(
        "Stop",
        "debug-stop",
        () => {
          run("bromine.stop");
        },
        { disabled: busy },
      ),
    ),
    h("div", { class: "rows" }, row("Slot", String(active.slot)), buildRow(active)),
    ...templateList(active, state),
  );
}

function programRow(device: DeviceView, program: DeviceView["programs"][number]): HTMLElement {
  const name = program.name || `slot_${String(program.slot)}.bin`;
  const ref = { port: device.port, slot: program.slot };
  return h(
    "div",
    { class: "item", title: [name, bytes(program.size), program.date].filter(Boolean).join("\n") },
    h("span", { class: "slot" }, String(program.slot)),
    h("span", { class: "item-label" }, name),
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

function editable(value: string | undefined, title: string, onClick: () => void): Child[] {
  return [
    value ?? muted("not set"),
    h("span", { class: "row-action" }, iconButton("edit", title, onClick)),
  ];
}

function deviceBody(device: DeviceView): Child[] {
  const ref = { port: device.port };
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
      row(
        "Team",
        ...editable(device.team, "Set team number", () => {
          run("bromine.setTeamNumber", ref);
        }),
      ),
      row(
        "Robot",
        ...editable(device.robot, "Set robot name", () => {
          run("bromine.setRobotName", ref);
        }),
      ),
      row("VEXos", device.vexos ?? muted("unknown")),
    ),
    h("div", { class: "subheader" }, h("span", {}, "Programs")),
    ...device.programs.map((program) => programRow(device, program)),
    device.programs.length === 0 ? h("div", { class: "empty" }, "None") : null,
  ];
}

function device(device: DeviceView, state: DashboardState): HTMLElement {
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
      h(
        "span",
        { class: "card-actions" },
        iconButton("refresh", "Refresh", () => {
          run("bromine.refreshDevices", ref);
        }),
      ),
    ),
    ...deviceBody(device),
    h(
      "div",
      { class: "button-row" },
      button("Terminal", "terminal", () => {
        run("bromine.terminal");
      }),
      button(
        "Screenshot",
        "device-camera",
        () => {
          run("bromine.capture", ref);
        },
        { disabled: busy },
      ),
    ),
  );
}

function deviceSection(state: DashboardState): HTMLElement {
  const actions = [
    iconButton("refresh", "Refresh", () => {
      run("bromine.refreshDevices");
    }),
  ];
  return section(
    "brain",
    "V5",
    undefined,
    actions,
    ...(state.devices.length === 0
      ? [
          h("p", { class: "empty" }, "Nothing connected. Plug in a brain or controller with USB."),
          button(
            "Check Installation",
            "checklist",
            () => {
              run("bromine.doctor");
            },
            { class: "wide" },
          ),
        ]
      : state.devices.map((entry) => device(entry, state))),
  );
}

function crashItem(crash: CrashView): HTMLElement {
  const meta = [crash.task, ago(crash.time)].filter(Boolean).join(", ");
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

function crashSection(state: DashboardState): HTMLElement | null {
  if (state.crashes.length === 0) {
    return null;
  }
  return section(
    "crashes",
    "Crashes",
    String(state.crashes.length),
    [
      iconButton("clear-all", "Clear", () => {
        run("bromine.clearCrashes");
      }),
    ],
    ...state.crashes.map(crashItem),
  );
}

function render(): void {
  const state = current;
  if (!state) {
    return;
  }
  const crashes = crashSection(state);
  mount([
    state.busy
      ? h("div", { class: "busy" }, h("div", { class: "busy-bar" }))
      : h("div", { class: "busy idle" }),
    projectSection(state),
    deviceSection(state),
    ...(crashes ? [crashes] : []),
  ]);
}

listen((message) => {
  if (message.type === "dashboard") {
    current = message.state;
    render();
  }
});
