# Bromine

Bromine builds PROS projects and uploads them to a VEX V5 brain. It uses Bromine OS, an open-source rewrite of the PROS 4 kernel and CLI, and works with your existing PROS projects.

Bromine is still in preview, so if you find a bug or something behaves differently from PROS, open an issue on GitHub with the output from the Bromine log.

## Getting started

1. Install the extension.
2. Open a folder with a `project.pros` in it, or run `Bromine: New Project`.
3. Wait for setup to finish. The first time, the extension downloads the `bromine` CLI and the ARM toolchain into its own storage, which can take a few minutes. You don't need Python, pros-cli or any PATH changes.
4. Plug in the brain or a controller and click `Build & Upload` in the Bromine sidebar.

The `Get Started` walkthrough goes over the same steps, plus moving a PROS project to the Bromine kernel.

## Features

- Build, upload, run and stop from the sidebar, the status bar or the editor title bar
- Brain terminal, with errors in red and input sent one line at a time
- The V5 view shows the VEXos version and program slots, lets you edit the team number and robot name in place, and takes screenshots of the brain
- Hot and cold image sizes after every build, with a warning once the hot image passes 90% of its 8 MiB
- Crash addresses printed in the terminal turn into links to the line that crashed (`Go to Address` looks one up by hand)
- The Templates view installs, updates and removes libraries; LemLib, EZ-Template, robodash, ARMS and OkapiLib are there out of the box
- `Switch to Bromine Kernel` for projects on the PROS kernel. It swaps the kernel and liblvgl and leaves your own files alone
- A form for editing `project.pros` (name, slot, icon, what to do after upload)
- IntelliSense from the `compile_commands.json` each build writes, for clangd or Microsoft's C/C++ extension
- Build errors in the Problems panel and a `bromine` task type for `tasks.json`

## Settings

| Setting | Default | What it does |
|---------|---------|--------------|
| `bromine.cli.path` | empty | Use your own `bromine` executable instead of the downloaded one |
| `bromine.configureIntelliSense` | on | Point the C/C++ extension at `compile_commands.json` |
| `bromine.build.saveFiles` | on | Save modified project files before building |
| `bromine.upload.openTerminal` | off | Open the brain terminal after an upload |

## Not supported

Firmware updates and battery medic need VEX's closed-source `vexcom`, which Bromine doesn't download or run, so you'll still want VEXcode or the PROS extension around for those.

## License

MPL-2.0. The source is at [sub1inear/bromine-os](https://github.com/sub1inear/bromine-os).
