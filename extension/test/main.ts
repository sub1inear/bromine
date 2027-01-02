import * as assert from "node:assert/strict";
import * as fs from "node:fs";
import * as path from "node:path";
import { inspect } from "node:util";
import * as vscode from "vscode";
import { CrashLog } from "../src/os/crashes";
import type { Projects } from "../src/os/project";
import {
  alpha,
  answer,
  called,
  failure,
  forget,
  output,
  plugIn,
  received,
  reply,
  restorePrompts,
  result,
  type Test,
  temporary,
  until,
  workspace,
} from "./support";

const EXTENSION = "sublinear.bromine";
const MAIN = path.join(alpha, "src", "main.cpp");

const run = (command: string, ...args: unknown[]): Thenable<unknown> =>
  vscode.commands.executeCommand(command, ...args);

interface Manifest {
  readonly contributes: { readonly commands: readonly { readonly command: string }[] };
}

const tests: Readonly<Record<string, Test>> = {
  "every command in the manifest exists": async () => {
    const extension = vscode.extensions.getExtension(EXTENSION);
    assert.ok(extension);
    await extension.activate();
    const known = new Set(await vscode.commands.getCommands(true));
    const { contributes } = extension.packageJSON as Manifest;
    const missing = contributes.commands.filter(({ command }) => !known.has(command));
    assert.deepEqual(missing, []);
  },

  "tasks run the command line for each readable project": async () => {
    const tasks = await vscode.tasks.fetchTasks({ type: "bromine" });
    assert.equal(tasks.length, 10);
    const build = tasks.find((task) => task.name === "Build Alpha");
    assert.ok(build);
    const execution = build.execution;
    assert.ok(execution instanceof vscode.ProcessExecution);
    assert.deepEqual(execution.args, ["make", "--project", alpha]);
    assert.equal(build.group, vscode.TaskGroup.Build);
  },

  "a build saves files first and reports success": async () => {
    const document = await vscode.workspace.openTextDocument(MAIN);
    const edit = new vscode.WorkspaceEdit();
    edit.insert(document.uri, new vscode.Position(0, 0), "// edited\n");
    await vscode.workspace.applyEdit(edit);
    assert.equal(document.isDirty, true);
    const status = answer("setStatusBarMessage", () => ({ dispose: () => undefined }));
    await run("bromine.build");
    assert.equal(document.isDirty, false);
    assert.deepEqual(called(), [["make", "--project", alpha]]);
    assert.deepEqual(status.at(-1)?.[0], "$(check) Built Alpha");
  },

  "compiler messages become problems": async () => {
    const red = "\u001b[01;31m\u001b[K";
    const plain = "\u001b[m\u001b[K";
    reply(
      "make",
      output(`${red}src/main.cpp:2:12:${plain} ${red}error: ${plain}'x' was not declared`),
      output("src/main.cpp:1:5: note: declared here"),
      output("src/main.cpp:3: warning: no column"),
      output("make: *** [common.mk:1: bin/main.cpp.o] Error 1", "stderr"),
      failure("failed to build the project"),
      "@exit 1",
    );
    const errors = answer("showErrorMessage", () => undefined);
    const status = answer("setStatusBarMessage", () => ({ dispose: () => undefined }));
    await run("bromine.build");
    const problems = vscode.languages
      .getDiagnostics(vscode.Uri.file(MAIN))
      .filter((problem) => problem.source === "gcc");
    assert.deepEqual(
      problems.map((problem) => [problem.message, problem.range.start.line, problem.severity]),
      [
        ["'x' was not declared", 1, vscode.DiagnosticSeverity.Error],
        ["no column", 2, vscode.DiagnosticSeverity.Warning],
      ],
    );
    assert.equal(problems[0]?.range.start.character, 11);
    assert.equal(problems[0].relatedInformation?.[0]?.message, "declared here");
    assert.equal(status.at(-1)?.[0], "$(error) Build failed: 1 error");
    assert.equal(errors.length, 0);
    reply("make", failure("no toolchain"), "@exit 1");
    await run("bromine.build");
    assert.equal(errors[0]?.[0], "Build failed: no toolchain");
    assert.deepEqual(vscode.languages.getDiagnostics(vscode.Uri.file(MAIN)), []);
  },

  "a failed build is not uploaded": async () => {
    reply("make", failure("broken"), "@exit 1");
    answer("showErrorMessage", () => undefined);
    await run("bromine.buildUpload");
    assert.deepEqual(called(), [["make", "--project", alpha]]);
  },

  "uploads ask which of several devices to use": async () => {
    plugIn("COM3", "COM4");
    answer("showQuickPick", (items: readonly vscode.QuickPickItem[]) => items[1]);
    await run("bromine.buildUpload");
    const expected = [
      ["make", "--project", alpha],
      ["upload", alpha, "COM4"],
    ];
    assert.deepEqual(called().slice(0, 2), expected);
    forget();
    plugIn("COM3", "COM4");
    answer("showQuickPick", () => undefined);
    await run("bromine.upload");
    assert.deepEqual(called(), []);
  },

  "a running command can be cancelled and blocks others": async () => {
    reply("make", "@hang");
    const build = run("bromine.build");
    await until("the build", () => called().length > 0);
    await run("bromine.clean");
    assert.equal(called().length, 1);
    await run("bromine.cancel");
    await build;
    forget();
    await run("bromine.clean");
    assert.deepEqual(called(), [["make", "--project", alpha, "clean"]]);
  },

  "names with leading dashes and unusual lengths are handled": async () => {
    await run("bromine.setTeamNumber", { port: "COM3", value: "-1234A" });
    await run("bromine.setTeamNumber", { port: "COM3", value: "12345678" });
    await run("bromine.setRobotName", { port: "COM3", value: "" });
    const sets = called().filter((call) => call[1] === "set-variable");
    assert.deepEqual(sets, [["v5", "set-variable", "teamnumber", "--", "-1234A", "COM3"]]);
  },

  "removing something needs confirmation": async () => {
    let choice: string | undefined;
    answer("showWarningMessage", () => choice);
    const kernel = { name: "kernel" };
    await run("bromine.removeProgram", { port: "COM3", slot: 2 });
    await run("bromine.uninstallTemplate", kernel);
    await run("bromine.resetConductor");
    assert.deepEqual(called(), []);
    choice = "Remove";
    await run("bromine.removeProgram", { port: "COM3", slot: 2 });
    assert.deepEqual(called()[0], ["v5", "rm-program", "2", "COM3"]);
    forget();
    choice = "Uninstall";
    await run("bromine.uninstallTemplate", kernel);
    assert.deepEqual(called(), [["conductor", "uninstall", "--project", alpha, "kernel"]]);
  },

  "upgrades name the versions they install": async () => {
    const templates = [{ name: "kernel", upgrades: ["4.3.0", "4.2.4"] }, { name: "x" }];
    reply("conductor_info-project", result("project-report", { project: { templates } }));
    const asked = answer("showWarningMessage", () => "Upgrade");
    await run("bromine.upgradeProject");
    assert.match(String(asked[0]?.[0]), /Upgrade Alpha to kernel 4\.3\.0\?/);
    assert.deepEqual(called().at(-1), ["conductor", "upgrade", "--project", alpha]);
  },

  "switching kernels picks the Bromine build": async () => {
    const row = (name: string, version: string, location: string): unknown => ({
      name,
      version,
      location,
      target: "v5",
      local: false,
    });
    reply(
      "conductor_query-templates",
      result("template-query", [
        row("kernel", "4.2.3", "pros-mainline"),
        row("kernel", "4.2.3+bromine.2", "local"),
        row("kernel", "4.2.3+bromine.1", "bromine-mainline"),
      ]),
    );
    answer("showWarningMessage", () => "Switch");
    await run("bromine.switchKernel");
    const applied = called().find((call) => call[1] === "apply");
    assert.deepEqual(applied?.slice(4), [
      "--force-apply",
      "kernel@4.2.3+bromine.1",
      "--origin=bromine-mainline",
    ]);
  },

  "new projects need a free, valid name": async () => {
    answer("showOpenDialog", () => [vscode.Uri.file(workspace)]);
    let validate: ((text: string) => unknown) | undefined;
    answer("showInputBox", (options: vscode.InputBoxOptions) => {
      validate = options.validateInput?.bind(options);
      return " fresh ";
    });
    answer("showQuickPick", (items: readonly (string | object)[]) => items[0]);
    answer("showInformationMessage", () => undefined);
    reply("conductor_query-templates", result("template-query", []));
    await run("bromine.newProject");
    for (const name of ["", " ", "..", "a/b", "a:b", "alpha"]) {
      assert.equal(typeof validate?.(name), "string", name);
    }
    assert.equal(validate?.("fine"), undefined);
    const root = path.join(workspace, "fresh");
    const expected = ["conductor", "new-project", root, "v5", "latest", "--build-cache"];
    assert.deepEqual(called().at(-1), expected);
  },

  "the brain terminal carries text both ways": async () => {
    plugIn("COM3");
    reply("terminal", output("hello\n", "sout"), output("bad\n", "serr"), "@input typed.txt");
    let pty: vscode.Pseudoterminal | undefined;
    answer("createTerminal", (options: vscode.ExtensionTerminalOptions) => {
      pty = options.pty;
      return { show: () => undefined, dispose: () => undefined };
    });
    await run("bromine.terminal");
    assert.ok(pty);
    let shown = "";
    let closed = false;
    pty.onDidWrite((text) => {
      shown += text;
    });
    pty.onDidClose?.(() => {
      closed = true;
    });
    pty.open(undefined);
    await until("output", () => shown.includes("bad"));
    assert.ok(shown.includes("hello\r\n") && shown.includes("\u001b[31mbad\r\n\u001b[0m"));
    pty.handleInput?.("gx\u007fo");
    pty.handleInput?.("\u001b[A");
    pty.handleInput?.("\r");
    await until("typed text", () => received("typed.txt").endsWith("\n"));
    assert.equal(received("typed.txt"), "go\n");
    pty.handleInput?.("\u0003");
    await until("the end", () => shown.includes("Disconnected"));
    assert.equal(closed, false);
    pty.handleInput?.("x");
    assert.equal(closed, true);
    pty.close();
  },

  "crash reports from both kernels are read": async () => {
    for (const [file, title, trace] of [
      ["bromine-crash.txt", "Data abort", ["0x038073b2", "0x0380757e", "0x0380b12c"]],
      ["pros-crash.txt", "Data abort", ["0x0380b4d2"]],
    ] as const) {
      const text = fs.readFileSync(path.join(temporary, "data", file), "utf8");
      const state = {
        get: (_key: string, fallback: unknown) => fallback,
        update: () => Promise.resolve(),
        keys: () => [],
      };
      const log = new CrashLog(
        state as unknown as vscode.Memento,
        {
          active: { name: "Alpha" },
        } as unknown as Projects,
      );
      for (let start = 0; start < text.length; start += 7) {
        log.feed(text.slice(start, start + 7));
      }
      const crash = await until("the crash", () => log.list[0]);
      log.dispose();
      assert.equal(log.list.length, 1);
      assert.equal(crash.title, title);
      assert.equal(crash.task, "User Initialization (PROS)");
      assert.equal(crash.project, "Alpha");
      for (const address of trace) {
        assert.ok(crash.addresses.includes(address), `${file} ${address}`);
      }
      assert.equal(new Set(crash.addresses.map(Number)).size, crash.addresses.length);
    }
  },

  "unpadded trace addresses from PROS are found": async () => {
    const state = {
      get: (_key: string, fallback: unknown) => fallback,
      update: () => Promise.resolve(),
      keys: () => [],
    };
    const log = new CrashLog(
      state as unknown as vscode.Memento,
      { active: undefined } as unknown as Projects,
    );
    log.feed("DATA ABORT EXCEPTION\n\nBEGIN STACK TRACE\n\t0x780b4d2\n\t0x3812345\n");
    const crash = await until("the crash", () => log.list[0]);
    log.dispose();
    assert.deepEqual(crash.addresses, ["0x0780b4d2", "0x03812345"]);
  },

  "an address opens its source line": async () => {
    fs.mkdirSync(path.join(alpha, "bin"), { recursive: true });
    for (const name of ["monolith.bin", "monolith.elf"]) {
      fs.writeFileSync(path.join(alpha, "bin", name), "");
    }
    reply("toolchain_path", result("toolchain-path", { directories: [temporary] }));
    reply("-f", "opcontrol()", "./src/main.cpp:2 (discriminator 3)");
    await run("bromine.revealAddress", "0x03800abc");
    const editor = vscode.window.activeTextEditor;
    assert.ok(editor);
    assert.equal(editor.document.uri.fsPath.toLowerCase(), MAIN.toLowerCase());
    assert.equal(editor.selection.active.line, 1);
    const elf = path.join(alpha, "bin", "monolith.elf");
    assert.deepEqual(called().at(-1), ["-f", "-C", "-i", "-e", elf, "0x03800abc"]);
    forget();
    await run("bromine.revealAddress", "0x00001000");
    assert.deepEqual(called(), []);
    const told = answer("showInformationMessage", () => undefined);
    reply("-f", "??", "??:0");
    await run("bromine.revealAddress", "0x03800abc");
    assert.match(String(told[0]?.[0]), /not in monolith\.elf/);
  },

  "new source files join the compile commands": async () => {
    const database = path.join(alpha, "compile_commands.json");
    const model = { arguments: ["clang++", "-c", MAIN], directory: alpha, file: MAIN };
    fs.writeFileSync(database, JSON.stringify([model]));
    const added = path.join(alpha, "src", "added.cpp");
    const edit = new vscode.WorkspaceEdit();
    edit.createFile(vscode.Uri.file(added));
    edit.createFile(vscode.Uri.file(path.join(alpha, "src", "notes.txt")));
    await vscode.workspace.applyEdit(edit);
    const entries = await until("the entry", () => {
      const text = fs.readFileSync(database, "utf8");
      const found = text ? (JSON.parse(text) as (typeof model)[]) : [];
      return found.length > 1 ? found : undefined;
    });
    assert.equal(entries.length, 2);
    const entry = entries[1];
    assert.equal(entry?.file.toLowerCase(), added.toLowerCase());
    assert.deepEqual(entry.arguments.slice(0, 2), ["clang++", "-c"]);
  },

  "the project editor opens": async () => {
    await run("bromine.projectSettings", alpha);
    const tab = vscode.window.tabGroups.activeTabGroup.activeTab;
    assert.ok(tab?.input instanceof vscode.TabInputCustom);
    assert.equal(tab.input.viewType, "bromine.projectEditor");
  },

  "the Path and Scope sessions start": async () => {
    await run("bromine.path.open");
    await until("the route session", () => called().find((call) => call[0] === "path"));
    await run("bromine.scope.open");
    const call = await until("the Scope session", () => called().find((c) => c[0] === "scope"));
    assert.deepEqual(call, ["scope", "serve", "--stdio", "--project", alpha]);
  },
};

function report(text: string): void {
  fs.appendFileSync(path.join(temporary, "results.txt"), `${text}\n`);
}

async function started(): Promise<void> {
  await vscode.extensions.getExtension(EXTENSION)?.activate();
  await until("the startup template lookup", () =>
    called().find((call) => call[1] === "query-templates"),
  );
}

export async function runTests(): Promise<void> {
  await started();
  let failed = 0;
  for (const [name, test] of Object.entries(tests)) {
    forget();
    try {
      await test();
      report(`ok      ${name}`);
    } catch (error) {
      failed += 1;
      report(`FAILED  ${name}\n${inspect(error)}`);
    } finally {
      restorePrompts();
    }
  }
  if (failed > 0) {
    throw new Error(`${String(failed)} tests failed`);
  }
}

export { runTests as run };
