/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

import { writeFile } from "node:fs/promises";

const RELEASES = "https://github.com/sub1inear/bromine-os/releases/download";
const PIN_FILE = new URL("src/os/pin.json", import.meta.url);
const VERSION_PATTERN = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/;
const LINE_PATTERN = /^([0-9a-f]{64}) [ *](\S+)$/;
const ARCHIVE_PATTERN = /\.(?:zip|tar\.gz)$/;
const INDENT = 2;

const version = process.argv[2];
if (!version || !VERSION_PATTERN.test(version)) {
  console.error("usage: npm run pin-cli -- <version>");
  process.exit(1);
}

const url = `${RELEASES}/cli-v${version}/SHA256SUMS`;
const response = await fetch(url);
if (!response.ok) {
  console.error(`${url}: ${response.status} ${response.statusText}`);
  process.exit(1);
}

const prefix = `bromine-${version}-`;
const sha256 = {};
for (const line of (await response.text()).split(/\r?\n/)) {
  const match = LINE_PATTERN.exec(line.trim());
  if (match && match[2].startsWith(prefix) && ARCHIVE_PATTERN.test(match[2])) {
    sha256[match[2].slice(prefix.length).replace(ARCHIVE_PATTERN, "")] = match[1];
  }
}
if (Object.keys(sha256).length === 0) {
  console.error(`${url}: no bromine ${version} archives listed`);
  process.exit(1);
}

await writeFile(PIN_FILE, `${JSON.stringify({ version, sha256 }, null, INDENT)}\n`);
for (const [target, hash] of Object.entries(sha256)) {
  console.log(`${target} ${hash}`);
}
