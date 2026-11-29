import * as fs from "node:fs";
import * as esbuild from "esbuild";

const production = process.argv.includes("--production");
const watch = process.argv.includes("--watch");
const site = process.argv.includes("--site");

const DIST = site ? "dist-site" : "dist";
const WEB_MODULE =
  process.env.BROMINE_WEB_WASM ?? "../cli/target/wasm32-wasip1/release/bromine_web.wasm";
const WEB_DIR = "web";
const WEB_FILE = "bromine_web.wasm";
const APPS = [
  {
    name: "path",
    title: "Bromine Path",
    icon: "milestone",
    summary: "Draw and edit autonomous routes. Changes are written into your code.",
  },
  {
    name: "scope",
    title: "Bromine Scope",
    icon: "pulse",
    summary: "Lay out the field, graphs and console, with your routes on the field.",
  },
];
const CODICONS = "node_modules/@vscode/codicons";
const CODICON_FILES = [
  ["dist/codicon.css", "codicon.css"],
  ["dist/codicon.ttf", "codicon.ttf"],
  ["LICENSE", "LICENSE"],
];
const COPIED_FILES = ["LICENSE", "THIRD_PARTY_NOTICES.md"];
const ICONS = "icons";
const ICON_COLORS = { light: "#424242", dark: "#C5C5C5" };
const CURRENT_COLOR = "currentColor";
const FIELDS = "fields";
const FIELD_IMAGE = /\.png$/;
const POLICY = [
  "default-src 'none'",
  "style-src 'self'",
  "font-src 'self'",
  "img-src 'self' data:",
  site ? "script-src 'self' 'wasm-unsafe-eval'" : "script-src 'self'",
  "connect-src 'self'",
].join("; ");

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

function page(name, title) {
  return `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<meta http-equiv="Content-Security-Policy" content="${POLICY}">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>${title}</title>
<base href="../">
<link rel="icon" href="${ICONS}/${name}-dark.svg" type="image/svg+xml">
<link href="codicons/codicon.css" rel="stylesheet">
<link href="shared/style.css" rel="stylesheet">
</head>
<body>
<div id="root"></div>
<script src="${name}/main.js"></script>
</body>
</html>
`;
}

function landing() {
  const cards = APPS.map(
    ({ name, title, icon, summary }) => `<a class="site-card" href="${name}/">
<h2><i class="codicon codicon-${icon}"></i>${title}</h2>
<p>${summary}</p>
</a>`,
  ).join("\n");
  return `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<meta http-equiv="Content-Security-Policy" content="${POLICY}">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>Bromine</title>
<link rel="icon" href="${ICONS}/path-dark.svg" type="image/svg+xml">
<link href="codicons/codicon.css" rel="stylesheet">
<link href="shared/style.css" rel="stylesheet">
</head>
<body class="builtin-theme">
<main class="site-landing">
<h1>Bromine</h1>
<p class="muted">Open a project folder from your computer. Files stay on your computer.</p>
${cards}
</main>
</body>
</html>
`;
}

fs.rmSync(DIST, { recursive: true, force: true });
fs.mkdirSync(`${DIST}/codicons`, { recursive: true });
for (const [from, to] of CODICON_FILES) {
  fs.copyFileSync(`${CODICONS}/${from}`, `${DIST}/codicons/${to}`);
}
for (const file of COPIED_FILES) {
  fs.copyFileSync(file, `${DIST}/${file}`);
}
fs.mkdirSync(`${DIST}/${FIELDS}`, { recursive: true });
for (const file of fs.readdirSync(FIELDS).filter((entry) => FIELD_IMAGE.test(entry))) {
  fs.copyFileSync(`${FIELDS}/${file}`, `${DIST}/${FIELDS}/${file}`);
}
fs.mkdirSync(`${DIST}/${ICONS}`, { recursive: true });
for (const { name, title, icon } of APPS) {
  const svg = fs.readFileSync(`${CODICONS}/src/icons/${icon}.svg`, "utf8");
  for (const [theme, color] of Object.entries(ICON_COLORS)) {
    fs.writeFileSync(`${DIST}/${ICONS}/${name}-${theme}.svg`, svg.replace(CURRENT_COLOR, color));
  }
  fs.mkdirSync(`${DIST}/${name}`, { recursive: true });
  fs.writeFileSync(`${DIST}/${name}/index.html`, page(name, title));
}

if (site) {
  if (!fs.existsSync(WEB_MODULE)) {
    console.error(`[ERROR] ${WEB_MODULE} is missing; build cli/web for wasm32-wasip1 first`);
    process.exit(1);
  }
  fs.mkdirSync(`${DIST}/${WEB_DIR}`, { recursive: true });
  fs.copyFileSync(WEB_MODULE, `${DIST}/${WEB_DIR}/${WEB_FILE}`);
  fs.writeFileSync(`${DIST}/index.html`, landing());
}

const context = await esbuild.context({
  entryPoints: [
    ...APPS.map(({ name }) => ({ in: `${name}/main.ts`, out: `${name}/main` })),
    { in: "shared/style.css", out: "shared/style" },
  ],
  bundle: true,
  format: "iife",
  minify: production,
  sourcemap: !production,
  sourcesContent: false,
  platform: "browser",
  target: "es2022",
  outdir: DIST,
  logLevel: "silent",
  plugins: [problemMatcher],
});

if (watch) {
  await context.watch();
} else {
  await context.rebuild();
  await context.dispose();
}
