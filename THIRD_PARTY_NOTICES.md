# Third-Party Notices

Bromine OS is licensed under the [Mozilla Public License 2.0](LICENSE). It
contains or is derived from the following third-party code:

- [PROS](https://github.com/purduesigbots/pros) kernel, Copyright (c) Purdue
  University ACM SIGBots, licensed under the
  [Mozilla Public License 2.0](https://mozilla.org/MPL/2.0/). The kernel in
  [kernel/](kernel/) is derived from it.
- [FreeRTOS-Kernel](https://github.com/FreeRTOS/FreeRTOS-Kernel) V11.3.3,
  Copyright (C) Amazon.com, Inc. or its affiliates, MIT licensed. Included
  unmodified as a submodule at [kernel/freertos/](kernel/freertos/).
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

The MIT license under which vex-sdk and vex-hal are distributed:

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

VEX and V5 are trademarks of Innovation First, Inc. This project is not
affiliated with or endorsed by VEX Robotics or Innovation First.
