/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import * as fs from "node:fs";
import * as esbuild from "esbuild";

const production = process.argv.includes("--production");
const watch = process.argv.includes("--watch");

const problemMatcher = {
  name: "problem-matcher",
  setup(build) {
    build.onStart(() => {
      console.log("[watch] build started");
    });
    build.onEnd((result) => {
      for (const { text, location } of result.errors) {
        console.error(`[ERROR] ${text}`);
        if (location) {
          console.error(`    ${location.file}:${location.line}:${location.column}:`);
        }
      }
      console.log("[watch] build finished");
    });
  },
};

const BUNDLED_LICENSES = "dist/THIRD_PARTY_LICENSES.txt";
const BUNDLED_HEADER = "Licenses of the npm packages bundled into dist/extension.js.";
const SEPARATOR_WIDTH = 80;
const SEPARATOR = "=".repeat(SEPARATOR_WIDTH);
const PACKAGE_PATH = /node_modules\/((?:@[^/]+\/)?[^/]+)\//;
const LICENSE_FILE = /^licen[cs]e/i;

function packageLicense(name) {
  const directory = `node_modules/${name}`;
  const { version, license } = JSON.parse(fs.readFileSync(`${directory}/package.json`, "utf8"));
  const file = fs.readdirSync(directory).find((entry) => LICENSE_FILE.test(entry));
  if (!file) {
    throw new Error(`${name} has no license file`);
  }
  const text = fs.readFileSync(`${directory}/${file}`, "utf8").trim();
  return [SEPARATOR, `${name} ${version} (${license})`, "", text, ""].join("\n");
}

const bundledLicenses = {
  name: "bundled-licenses",
  setup(build) {
    build.onEnd((result) => {
      if (!result.metafile) {
        return;
      }
      const packages = new Set();
      for (const input of Object.keys(result.metafile.inputs)) {
        const match = PACKAGE_PATH.exec(input);
        if (match?.[1]) {
          packages.add(match[1]);
        }
      }
      const sections = [...packages].sort().map(packageLicense);
      fs.writeFileSync(BUNDLED_LICENSES, [BUNDLED_HEADER, "", ...sections].join("\n"));
    });
  },
};

const CODICONS = "node_modules/@vscode/codicons";
const CODICON_FILES = [
  ["dist/codicon.css", "codicon.css"],
  ["dist/codicon.ttf", "codicon.ttf"],
  ["LICENSE", "LICENSE"],
];

fs.mkdirSync("dist/codicons", { recursive: true });
for (const [from, to] of CODICON_FILES) {
  fs.copyFileSync(`${CODICONS}/${from}`, `dist/codicons/${to}`);
}

fs.cpSync("assets/logos", "dist/logos", { recursive: true });
fs.copyFileSync("assets/icon.png", "dist/logos/bromine.png");

const UI_BUNDLE = "../ui/dist";
const UI_ENTRY = `${UI_BUNDLE}/path/main.js`;

if (!fs.existsSync(UI_ENTRY)) {
  throw new Error(`${UI_ENTRY} is missing; run npm ci and npm run build in ui/ first`);
}
fs.rmSync("dist/ui", { recursive: true, force: true });
fs.cpSync(UI_BUNDLE, "dist/ui", { recursive: true });

const contexts = await Promise.all([
  esbuild.context({
    entryPoints: ["src/main.ts"],
    bundle: true,
    format: "cjs",
    minify: production,
    sourcemap: !production,
    sourcesContent: false,
    platform: "node",
    target: "node18",
    outfile: "dist/extension.js",
    external: ["vscode"],
    metafile: true,
    logLevel: "silent",
    plugins: [problemMatcher, bundledLicenses],
  }),
  esbuild.context({
    entryPoints: [
      "src/webview/dashboard.ts",
      "src/webview/catalog.ts",
      "src/webview/settings.ts",
      "src/webview/style.css",
    ],
    bundle: true,
    format: "iife",
    minify: production,
    sourcemap: !production,
    sourcesContent: false,
    platform: "browser",
    target: "es2022",
    outdir: "dist/webview",
    logLevel: "silent",
    plugins: [problemMatcher],
  }),
]);

if (watch) {
  await Promise.all(contexts.map((context) => context.watch()));
} else {
  await Promise.all(contexts.map((context) => context.rebuild()));
  await Promise.all(contexts.map((context) => context.dispose()));
}
