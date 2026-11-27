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

const contexts = await Promise.all([
  esbuild.context({
    entryPoints: ["src/extension.ts"],
    bundle: true,
    format: "cjs",
    minify: production,
    sourcemap: !production,
    sourcesContent: false,
    platform: "node",
    target: "node18",
    outfile: "dist/extension.js",
    external: ["vscode"],
    logLevel: "silent",
    plugins: [problemMatcher],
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
