import { execFileSync } from "node:child_process";
import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import { runTests } from "@vscode/test-electron";
import * as esbuild from "esbuild";

const extension = path.resolve(import.meta.dirname, "..");
const output = path.join(extension, "out");
const base = process.platform === "win32" ? os.tmpdir() : "/tmp";
const temporary = fs.realpathSync.native(fs.mkdtempSync(path.join(base, "bromine-extension-")));
const suffix = process.platform === "win32" ? ".exe" : "";
const fake = path.join(temporary, `bromine${suffix}`);
const replies = path.join(temporary, "replies");
const workspace = path.join(temporary, "workspace");
const profile = path.join(temporary, "profile");

function write(file, data) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, typeof data === "string" ? data : JSON.stringify(data));
}

function project(name, templates, options) {
  const state = { project_name: name, target: "v5", templates, upload_options: options };
  return { "py/object": "pros.conductor.project.Project", "py/state": state };
}

function template(name, version, origin) {
  return { "py/state": { name, version, target: "v5", metadata: { origin } } };
}

try {
  await esbuild.build({
    entryPoints: [path.join(extension, "test/main.ts")],
    bundle: true,
    format: "cjs",
    platform: "node",
    target: "node18",
    sourcemap: "inline",
    outfile: path.join(output, "test.js"),
    external: ["vscode"],
  });
  execFileSync("rustc", ["--edition", "2021", "-o", fake, path.join(extension, "test/fake.rs")], {
    stdio: "inherit",
  });
  fs.copyFileSync(fake, path.join(temporary, `arm-none-eabi-addr2line${suffix}`));
  fs.cpSync(path.join(extension, "test/data"), path.join(temporary, "data"), { recursive: true });
  const kernel = template("kernel", "4.2.3", "pros-mainline");
  write(path.join(workspace, "alpha/project.pros"), project("Alpha", { kernel }, { slot: "3" }));
  write(path.join(workspace, "alpha/src/main.cpp"), "int main() {\n    return x;\n}\n");
  write(path.join(workspace, "beta/project.pros"), project("Beta", {}, {}));
  write(path.join(workspace, "broken/project.pros"), "{");
  write(path.join(replies, "reply_--version.txt"), "bromine 9.9.9\n");
  write(
    path.join(replies, "reply_toolchain_list.txt"),
    `${JSON.stringify({ type: "result", kind: "toolchain-list", data: [] })}\n`,
  );
  write(path.join(profile, "User/settings.json"), {
    "bromine.cli.path": fake,
    "workbench.startupEditor": "none",
    "telemetry.telemetryLevel": "off",
    "update.mode": "none",
    "chat.disableAIFeatures": true,
    "extensions.autoCheckUpdates": false,
  });
  const executable = process.env.VSCODE_EXECUTABLE;
  await runTests({
    ...(executable ? { vscodeExecutablePath: executable } : {}),
    extensionDevelopmentPath: extension,
    extensionTestsPath: path.join(output, "test.js"),
    extensionTestsEnv: { BROMINE_FAKE: replies, BROMINE_TEST: temporary },
    launchArgs: [
      workspace,
      `--user-data-dir=${profile}`,
      `--extensions-dir=${path.join(temporary, "extensions")}`,
      "--disable-extensions",
      "--disable-workspace-trust",
      "--skip-welcome",
      "--skip-release-notes",
    ],
  });
} finally {
  const results = path.join(temporary, "results.txt");
  if (fs.existsSync(results)) {
    process.stdout.write(`\n${fs.readFileSync(results, "utf8")}`);
  }
  fs.rmSync(temporary, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
}
