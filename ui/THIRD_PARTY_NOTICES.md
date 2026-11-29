# Third-Party Notices

Bromine Path and Bromine Scope are licensed under the
[GNU General Public License version 3 only](LICENSE). Files with a
[Mozilla Public License 2.0](https://mozilla.org/MPL/2.0/) header come from the
Bromine OS extension and stay under that license. The UI contains or is derived
from the following third-party code:

- The Bromine OS extension, licensed under the
  [Mozilla Public License 2.0](https://mozilla.org/MPL/2.0/).
  [shared/dom.ts](shared/dom.ts) and [shared/controls.css](shared/controls.css)
  are its webview DOM helpers and control styles.
- [Visual Studio Code](https://github.com/microsoft/vscode), Copyright (c)
  Microsoft Corporation, MIT licensed. The colors in
  [shared/theme.css](shared/theme.css) are taken from its Dark Modern and Light
  Modern themes.
- [path.jerryio](https://github.com/Jerrylum/path.jerryio), Copyright (c)
  Jerry Lum, licensed under the
  [GNU General Public License version 3](https://www.gnu.org/licenses/gpl-3.0.html).
  [fields/override.png](fields/override.png) is its
  `public/precache/V5RC-Override-H2H-TopDownHighlighted-TileColor66_71@0.1+2000px.png`
  and [fields/blank.png](fields/blank.png) its
  `public/precache/V5RC-FieldPerimeter-12ft12ft-TopDown-TileColor66_71@1.0.png`.
  Both are renders of VEX fields and game elements. Their extent (3690 mm)
  comes from its `src/core/Asset.ts`. [path/geometry.ts](path/geometry.ts) is
  ported from its `src/core/Magnet.ts` and the line helpers in
  `src/core/Calculation.ts`, and the waypoint, heading and click interactions
  in [path/canvas.ts](path/canvas.ts) follow its
  `src/app/common.blocks/field-canvas/ControlElement.tsx` and
  `FieldCanvasElement.tsx`.
- [Codicons](https://github.com/microsoft/vscode-codicons), Copyright (c)
  Microsoft Corporation. The icon font is licensed under
  [Creative Commons Attribution 4.0 International](https://creativecommons.org/licenses/by/4.0/)
  and its code under the MIT license. The UI ships `codicon.css` and
  `codicon.ttf` unmodified, with their license, in `dist/codicons/`. The tab
  and page icons in `dist/icons/` are its `pulse.svg` and `milestone.svg`
  with the color filled in.
- [browser_wasi_shim](https://github.com/bjorn3/browser_wasi_shim), Copyright
  (c) bjorn3 and contributors, licensed under MIT or Apache-2.0 (used here
  under MIT). It is bundled into the pages and runs the website's
  `web/bromine_web.wasm`.
- The website's `web/bromine_web.wasm` is built from `cli/web` in this
  repository (Mozilla Public License 2.0) and the Rust crates it uses, listed
  with their licenses in `cli/THIRD_PARTY_NOTICES.md`. It also contains
  [tree-sitter](https://github.com/tree-sitter/tree-sitter) and
  [tree-sitter-cpp](https://github.com/tree-sitter/tree-sitter-cpp), both
  MIT licensed, and [wasi-libc](https://github.com/WebAssembly/wasi-libc),
  licensed under Apache-2.0 WITH LLVM-exception, Apache-2.0 or MIT, with
  parts from musl (MIT).

The MIT license under which Visual Studio Code is distributed:

> Permission is hereby granted, free of charge, to any person obtaining a copy
> of this software and associated documentation files (the "Software"), to deal
> in the Software without restriction, including without limitation the rights
> to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
> copies of the Software, and to permit persons to whom the Software is
> furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in
> all copies or substantial portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
> IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
> FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
> AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
> LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
> OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
> SOFTWARE.
