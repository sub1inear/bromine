/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import {
  type AfterUpload,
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
const AFTER_TEXT: Readonly<Record<AfterUpload, string>> = {
  screen: "shows the run screen",
  run: "runs",
  none: "does nothing",
};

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
      h(
        "span",
        {},
        h(
          "strong",
          {},
          `${project.name} runs the ${originLabel(kernel.origin) || "PROS"} kernel ${kernel.version}.`,
        ),
        " Switch to the Bromine kernel to run Bromine on the brain. Your code stays the same.",
      ),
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
    return row("Build", muted("not built yet"));
  }
  const parts: Child[] = [];
  if (build.hot !== undefined) {
    const share = build.hot / HOT_LIMIT;
    const text = `hot ${bytes(build.hot)}`;
    parts.push(
      share >= HOT_WARNING
        ? h(
            "span",
            {
              class: "warning",
              title: `${String(Math.round(share * PERCENT))}% of the 8 MiB hot region`,
            },
            icon("warning"),
            text,
          )
        : text,
    );
    if (build.cold !== undefined) {
      parts.push(`, cold ${bytes(build.cold)}`);
    }
  } else if (build.monolith !== undefined) {
    parts.push(bytes(build.monolith));
  }
  parts.push(muted(` · ${ago(build.built)}`));
  return row("Build", ...parts);
}

function templateRow(project: ProjectView, template: TemplateView): HTMLElement {
  const isKernel = template.name === KERNEL;
  const origin = isKernel ? originLabel(template.origin) : "";
  return h(
    "div",
    { class: "item" },
    icon(isKernel ? "chip" : "package"),
    h("span", { class: "item-label" }, template.name),
    h("span", { class: "item-description" }, template.version, origin ? muted(` ${origin}`) : null),
    template.upgrade
      ? h(
          "button",
          {
            class: "pill",
            title: `Upgrade ${template.name} to ${template.upgrade}`,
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
      iconButton("trash", `Remove ${template.name} from ${project.name}`, () => {
        run("bromine.uninstallTemplate", { name: template.name });
      }),
    ),
  );
}

function projectCard(project: ProjectView, state: DashboardState): HTMLElement {
  const busy = state.busy !== undefined;
  const upgrades = project.templates.filter((template) => template.upgrade).length;
  return h(
    "div",
    { class: "card" },
    h(
      "div",
      { class: "card-header" },
      icon("project"),
      h("span", { class: "card-title" }, project.name),
      muted(project.target),
      h(
        "span",
        { class: "card-actions" },
        iconButton("settings-gear", "Project settings", () => {
          run("bromine.projectSettings", project.root);
        }),
      ),
    ),
    kernelCallout(project),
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
    h(
      "div",
      { class: "rows" },
      row(
        "Upload",
        `slot ${String(project.slot)}, then ${AFTER_TEXT[project.after]}`,
        h(
          "a",
          {
            class: "link",
            onClick: () => {
              run("bromine.projectSettings", project.root);
            },
          },
          " Change",
        ),
      ),
      buildRow(project),
    ),
    h(
      "div",
      { class: "subheader" },
      h("span", {}, "Templates"),
      state.checking
        ? muted("checking for updates")
        : upgrades
          ? muted(`${String(upgrades)} update${upgrades > 1 ? "s" : ""}`)
          : null,
      h(
        "span",
        { class: "subheader-actions" },
        iconButton("refresh", "Check for updates", () => {
          run("bromine.checkUpgrades");
        }),
        iconButton("add", "Add a template", () => {
          run("bromine.templates.focus");
        }),
      ),
    ),
    ...project.templates.map((template) => templateRow(project, template)),
    project.templates.length === 0 ? h("div", { class: "empty" }, "No templates.") : null,
    upgrades > 1
      ? button(
          "Upgrade All",
          "arrow-circle-up",
          () => {
            run("bromine.upgradeProject");
          },
          { disabled: busy, class: "wide" },
        )
      : null,
    h(
      "div",
      { class: "links" },
      h(
        "a",
        {
          class: "link",
          onClick: () => {
            run("bromine.clean");
          },
        },
        "Clean",
      ),
      h(
        "a",
        {
          class: "link",
          onClick: () => {
            run("bromine.symbolize");
          },
        },
        "Go to address",
      ),
      h(
        "a",
        {
          class: "link",
          onClick: () => {
            run("bromine.projectSettings", project.root);
          },
        },
        "project.pros",
      ),
    ),
  );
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
        project.kernel && !isBromine(project.kernel)
          ? h("span", { class: "tag" }, "PROS kernel")
          : null,
      );
    }),
  );
}

function projectSection(state: DashboardState): HTMLElement {
  const active =
    state.projects.find((project) => project.root === state.active) ?? state.projects[0];
  const actions = [
    iconButton("new-folder", "New project", () => {
      run("bromine.newProject");
    }),
  ];
  if (!active) {
    return section(
      "project",
      "Project",
      undefined,
      actions,
      h("p", { class: "empty" }, "No PROS project is open."),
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
  return section(
    "project",
    state.projects.length > 1 ? "Projects" : "Project",
    state.projects.length > 1 ? String(state.projects.length) : undefined,
    actions,
    projectList(state),
    projectCard(active, state),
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
    h("span", { class: "item-description" }, bytes(program.size)),
    h(
      "span",
      { class: "item-actions" },
      iconButton("play", `Run slot ${String(program.slot)}`, () => {
        run("bromine.run", ref);
      }),
      iconButton("trash", `Remove slot ${String(program.slot)}`, () => {
        run("bromine.removeProgram", ref);
      }),
    ),
  );
}

function deviceCard(device: DeviceView, state: DashboardState): HTMLElement {
  const ref = { port: device.port };
  const busy = state.busy !== undefined;
  const body: Child[] = [];
  if (device.loading) {
    body.push(
      h("div", { class: "empty" }, icon("loading", "codicon-modifier-spin"), " Reading the brain"),
    );
  } else if (device.error) {
    body.push(h("div", { class: "error" }, icon("warning"), ` ${device.error}`));
  } else {
    body.push(
      h(
        "div",
        { class: "rows" },
        row("VEXos", device.vexos ?? muted("unknown")),
        row(
          "Team",
          device.team ?? muted("not set"),
          h(
            "a",
            {
              class: "link",
              onClick: () => {
                run("bromine.setTeamNumber", ref);
              },
            },
            " Change",
          ),
        ),
        row(
          "Robot",
          device.robot ?? muted("not set"),
          h(
            "a",
            {
              class: "link",
              onClick: () => {
                run("bromine.setRobotName", ref);
              },
            },
            " Change",
          ),
        ),
      ),
      h("div", { class: "subheader" }, h("span", {}, "Programs")),
      ...device.programs.map((program) => programRow(device, program)),
      device.programs.length === 0
        ? h("div", { class: "empty" }, "No programs on this brain.")
        : null,
    );
  }
  return h(
    "div",
    { class: "card" },
    h(
      "div",
      { class: "card-header" },
      icon(device.controller ? "game" : "circuit-board"),
      h("span", { class: "card-title" }, device.controller ? "V5 Controller" : "V5 Brain"),
      muted(device.port),
      h(
        "span",
        { class: "card-actions" },
        iconButton("refresh", "Refresh", () => {
          run("bromine.refreshDevices", ref);
        }),
      ),
    ),
    ...body,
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
      state.projects.length > 0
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

function brainSection(state: DashboardState): HTMLElement {
  const actions = [
    iconButton("terminal", "Brain terminal", () => {
      run("bromine.terminal");
    }),
    iconButton("refresh", "Look for devices", () => {
      run("bromine.refreshDevices");
    }),
  ];
  return section(
    "brain",
    "Brain",
    undefined,
    actions,
    ...(state.devices.length === 0
      ? [
          h("p", { class: "empty" }, "No brain or controller found. Plug one in with a USB cable."),
          h(
            "div",
            { class: "links" },
            h(
              "a",
              {
                class: "link",
                onClick: () => {
                  run("bromine.doctor");
                },
              },
              "Check installation",
            ),
          ),
        ]
      : state.devices.map((device) => deviceCard(device, state))),
  );
}

function crashItem(crash: CrashView): HTMLElement {
  const meta = [crash.task, crash.project, ago(crash.time)].filter(Boolean).join(" · ");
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
              "a",
              {
                class: "address",
                title: "Open the source line",
                onClick: () => {
                  run("bromine.revealAddress", address);
                },
              },
              address,
            ),
          ),
        )
      : null,
  );
}

function crashSection(state: DashboardState): HTMLElement {
  const actions = state.crashes.length
    ? [
        iconButton("clear-all", "Clear", () => {
          run("bromine.clearCrashes");
        }),
      ]
    : [];
  return section(
    "crashes",
    "Crashes",
    state.crashes.length ? String(state.crashes.length) : undefined,
    actions,
    ...(state.crashes.length === 0
      ? [
          h(
            "p",
            { class: "empty" },
            "Crashes printed in the brain terminal show up here. Click an address to open its source line.",
          ),
        ]
      : state.crashes.map(crashItem)),
  );
}

function render(): void {
  const state = current;
  if (!state) {
    return;
  }
  mount([
    state.busy
      ? h("div", { class: "busy" }, h("div", { class: "busy-bar" }), h("span", {}, state.busy))
      : h("div", { class: "busy idle" }),
    projectSection(state),
    brainSection(state),
    crashSection(state),
  ]);
}

listen((message) => {
  if (message.type === "dashboard") {
    current = message.state;
    render();
  }
});
