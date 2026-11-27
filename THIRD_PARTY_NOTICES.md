# Third-Party Notices

Bromine OS is licensed under the [Mozilla Public License 2.0](LICENSE). It
contains or is derived from the following third-party code:

- [PROS](https://github.com/purduesigbots/pros) kernel and
  [liblvgl](https://github.com/purduesigbots/liblvgl), Copyright (c) Purdue
  University ACM SIGBots, licensed under the
  [Mozilla Public License 2.0](https://mozilla.org/MPL/2.0/). The kernel in
  [kernel/](kernel/) is derived from them; the LLEMU headers in
  [kernel/liblvgl/include/liblvgl/](kernel/liblvgl/include/liblvgl/) are taken
  from liblvgl.
- [LVGL](https://github.com/lvgl/lvgl), Copyright (c) 2021 LVGL Kft, MIT
  licensed. Included unmodified as a submodule at
  [kernel/liblvgl/lvgl/](kernel/liblvgl/lvgl/) and built into the `liblvgl`
  template. The template also contains these components bundled with LVGL:
  - TLSF, Copyright (c) 2006-2016 Matthew Conte, BSD 3-Clause licensed (below).
  - LodePNG, Copyright (c) 2005-2023 Lode Vandevenne, zlib licensed.
  - TJpgDec, Copyright (C) 2021 ChaN, distributed under its own permissive
    license (see `src/libs/tjpgd/tjpgd.c` in LVGL).
  - gifdec, public domain.
  - Montserrat font bitmaps, Copyright 2011 The Montserrat Project Authors,
    licensed under the [SIL Open Font License 1.1](https://openfontlicense.org).
  - UNSCII font bitmaps, public domain.

  The extension shows the LVGL logo (`docs/favicon.png`) as
  [extension/assets/logos/lvgl.png](extension/assets/logos/lvgl.png).
- [DejaVu Fonts](https://dejavu-fonts.github.io) 2.37, Copyright (c) 2003
  Bitstream, Inc. (Bitstream Vera Fonts license); DejaVu changes are public
  domain. The LLEMU fonts in
  [kernel/liblvgl/src/fonts/](kernel/liblvgl/src/fonts/) are generated from
  DejaVu Sans Mono.
- [FreeRTOS-Kernel](https://github.com/FreeRTOS/FreeRTOS-Kernel) V11.3.3,
  Copyright (C) Amazon.com, Inc. or its affiliates, MIT licensed. Included
  unmodified as a submodule at [kernel/freertos/](kernel/freertos/).
- [m.css](https://github.com/mosra/m.css), Copyright (c) 2017-2025 Vladimír
  Vondruš and contributors, MIT licensed. Included unmodified as a submodule
  at [site/docs/m.css/](site/docs/m.css/); its Doxygen theme generates the
  documentation site and its stylesheet is published with it.
- [pros-vsc](https://github.com/purduesigbots/pros-vsc), Copyright (c) Purdue
  University ACM SIGBots, licensed under the
  [Mozilla Public License 2.0](https://mozilla.org/MPL/2.0/). The `project.pros`
  settings editor in [extension/src/](extension/src/) is derived from its
  project editor, and
  [extension/assets/logos/pros.png](extension/assets/logos/pros.png) is its
  `media/pros-color-icon.png`.
- [LemLib](https://github.com/LemLib/LemLib), Copyright (c) 2024 Liam Teale and
  LemLib contributors, MIT licensed.
  [extension/assets/logos/lemlib.png](extension/assets/logos/lemlib.png) is its
  `docs/icon.png`.
- [Codicons](https://github.com/microsoft/vscode-codicons), Copyright (c)
  Microsoft Corporation. The icon font is licensed under
  [Creative Commons Attribution 4.0 International](https://creativecommons.org/licenses/by/4.0/)
  and its code under the MIT license. The extension ships `codicon.css` and
  `codicon.ttf` unmodified, with their license, in `dist/codicons/`.
- [vex-sdk](https://github.com/vexide/vex-sdk), Copyright (c) 2025 vexide, MIT
  licensed. The V5 SDK declarations and jump table in [kernel/sdk/](kernel/sdk/)
  are derived from it.
- [vex-hal](https://github.com/2wiceUponATime/vex-hal), Copyright (c) 2026 Gabe
  Schrock, MIT licensed. Jump table offsets missing from or incorrect in vex-sdk
  are taken from it.
- [newlib](https://sourceware.org/newlib/) from the Arm GNU Toolchain
  14.3.Rel1 source release, distributed under the licenses listed in its
  `COPYING.NEWLIB` (BSD-style and similar permissive licenses). The template's
  `firmware/libc.a` and `firmware/libm.a` are built from it.

The PROS, LVGL and LemLib logos are trademarks of their owners. The extension
shows them only to label those projects' templates.

The MIT license under which vex-sdk, vex-hal, LVGL and LemLib are distributed:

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

The BSD 3-Clause license under which TLSF is distributed:

> Copyright (c) 2006-2016, Matthew Conte
> All rights reserved.
>
> Redistribution and use in source and binary forms, with or without
> modification, are permitted provided that the following conditions are met:
>
> - Redistributions of source code must retain the above copyright notice, this
>   list of conditions and the following disclaimer.
> - Redistributions in binary form must reproduce the above copyright notice,
>   this list of conditions and the following disclaimer in the documentation
>   and/or other materials provided with the distribution.
> - Neither the name of the copyright holder nor the names of its contributors
>   may be used to endorse or promote products derived from this software
>   without specific prior written permission.
>
> THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
> ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
> WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
> DISCLAIMED. IN NO EVENT SHALL MATTHEW CONTE BE LIABLE FOR ANY DIRECT,
> INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING,
> BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
> DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY
> OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING
> NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE,
> EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

VEX and V5 are trademarks of Innovation First, Inc. This project is not
affiliated with or endorsed by VEX Robotics or Innovation First.
