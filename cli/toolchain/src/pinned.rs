/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

pub(crate) const MAKE: &str = "make";
const ARM_NAME: &str = "Arm GNU Toolchain";
const ARM_TOOLS: &[&str] = &[
    "arm-none-eabi-gcc",
    "arm-none-eabi-g++",
    "arm-none-eabi-objcopy",
];
const ARM_BIN: &str = "bin";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Zip,
    TarXz,
}

#[derive(Debug, Clone, Copy)]
pub struct Component {
    pub name: &'static str,
    pub version: &'static str,
    pub directory: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    pub format: Format,
    pub bin: &'static str,
    pub tools: &'static [&'static str],
}

impl Component {
    pub fn file_name(&self) -> &'static str {
        self.url.rsplit('/').next().unwrap_or(self.url)
    }
}

#[cfg(all(windows, target_arch = "x86_64"))]
pub const COMPONENTS: &[Component] = &[
    Component {
        name: ARM_NAME,
        version: "14.3.rel1",
        directory: "arm-gnu-toolchain-14.3.rel1",
        url: "https://developer.arm.com/-/media/Files/downloads/gnu/14.3.rel1/binrel/arm-gnu-toolchain-14.3.rel1-mingw-w64-x86_64-arm-none-eabi.zip",
        sha256: "864c0c8815857d68a1bbba2e5e2782255bb922845c71c97636004a3d74f60986",
        format: Format::Zip,
        bin: ARM_BIN,
        tools: ARM_TOOLS,
    },
    Component {
        name: "xPack Windows Build Tools",
        version: "4.4.1-3",
        directory: "windows-build-tools-4.4.1-3",
        url: "https://github.com/xpack-dev-tools/windows-build-tools-xpack/releases/download/v4.4.1-3/xpack-windows-build-tools-4.4.1-3-win32-x64.zip",
        sha256: "113d4dfdbbc56dc9b865c9f75d38cd0da82f0d7094187e6f7a803fe6eef1d218",
        format: Format::Zip,
        bin: "bin",
        tools: &[MAKE, "sh"],
    },
];

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub const COMPONENTS: &[Component] = &[Component {
    name: ARM_NAME,
    version: "14.3.rel1",
    directory: "arm-gnu-toolchain-14.3.rel1",
    url: "https://developer.arm.com/-/media/Files/downloads/gnu/14.3.rel1/binrel/arm-gnu-toolchain-14.3.rel1-x86_64-arm-none-eabi.tar.xz",
    sha256: "8f6903f8ceb084d9227b9ef991490413014d991874a1e34074443c2a72b14dbd",
    format: Format::TarXz,
    bin: ARM_BIN,
    tools: ARM_TOOLS,
}];

#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
pub const COMPONENTS: &[Component] = &[Component {
    name: ARM_NAME,
    version: "14.3.rel1",
    directory: "arm-gnu-toolchain-14.3.rel1",
    url: "https://developer.arm.com/-/media/Files/downloads/gnu/14.3.rel1/binrel/arm-gnu-toolchain-14.3.rel1-aarch64-arm-none-eabi.tar.xz",
    sha256: "2d465847eb1d05f876270494f51034de9ace9abe87a4222d079f3360240184d3",
    format: Format::TarXz,
    bin: ARM_BIN,
    tools: ARM_TOOLS,
}];

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub const COMPONENTS: &[Component] = &[Component {
    name: ARM_NAME,
    version: "14.3.rel1",
    directory: "arm-gnu-toolchain-14.3.rel1",
    url: "https://developer.arm.com/-/media/Files/downloads/gnu/14.3.rel1/binrel/arm-gnu-toolchain-14.3.rel1-darwin-arm64-arm-none-eabi.tar.xz",
    sha256: "30f4d08b219190a37cded6aa796f4549504902c53cfc3c7e044a8490b6eba1f7",
    format: Format::TarXz,
    bin: ARM_BIN,
    tools: ARM_TOOLS,
}];

#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
pub const COMPONENTS: &[Component] = &[Component {
    name: ARM_NAME,
    version: "14.2.rel1",
    directory: "arm-gnu-toolchain-14.2.rel1",
    url: "https://developer.arm.com/-/media/Files/downloads/gnu/14.2.rel1/binrel/arm-gnu-toolchain-14.2.rel1-darwin-x86_64-arm-none-eabi.tar.xz",
    sha256: "2d9e717dd4f7751d18936ae1365d25916534105ebcb7583039eff1092b824505",
    format: Format::TarXz,
    bin: ARM_BIN,
    tools: ARM_TOOLS,
}];

#[cfg(not(any(
    all(windows, target_arch = "x86_64"),
    all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ),
    all(
        target_os = "macos",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ),
)))]
pub const COMPONENTS: &[Component] = &[];
