# Changelog

## 0.1.10

- Run Sim, Debug Sim and Sim in Scope use the project selected in the status
  bar and no longer ask which one to simulate.

## 0.1.9

- Bromine Sim works with the next sim core, which no longer clashes with
  projects that have their own `bromine::Device`, `Imu` or `Distance` class.

## 0.1.8

- Crash reports and terminal links find the addresses in stack traces from
  PROS kernels.
- Projects on the stock PROS kernel build on Windows.
- Non-English characters show correctly in the terminal and Scope.
- Adding a step in Path keeps the comment at the end of a line where it was,
  and numbers like `2.5L` are accepted.
- Updated axios to fix a security problem.
- Uses bromine 0.4.3.

## 0.1.7

- The Templates view shows updates for templates installed from a local file.

## 0.1.6

- Bromine Sim runs on Intel Macs.
- The sim core no longer needs AVX2, so it no longer stops with "illegal
  instruction" on older CPUs.

## 0.1.5

- A build writes `compile_commands.json` again from scratch when it is
  missing or older than the project's kernel, templates or makefiles, so
  clangd stops using PROS flags after a kernel switch.
- Switching a project to the Bromine OS kernel builds it afterwards.
- Deleting `compile_commands.json` brings back the prompt to build.
- Uses bromine 0.4.2.

## 0.1.4

- Path's library and export lists and the README call the robot library
  Bromine Lib.
- Uses bromine 0.4.1.

## 0.1.3

- Bromine Path can make a route without a project: pick Scratch in the route
  list, or open Path with no route chosen. Pick a library, then copy the code
  out or paste code in. The scratch code stays in VSCode and is never written
  to your files.
- When the workspace has several projects, the Project view shows one row for
  the active project. Click it to pick another from a searchable list.
- New projects show "Made with Bromine OS" on the brain.
- Uses bromine 0.4.0.

## 0.1.2

- The README says which editor title bar icons run and debug the sim.

## 0.1.1

- New icon.

## 0.1.0

- Bromine Sim is now part of this extension, which is renamed Bromine. Uninstall
  the separate Bromine Sim extension (`sublinear.bromine-sim`).
- The sim commands are now `bromine.sim.run` and `bromine.sim.debug`.
  Keybindings that use `bromine-sim.run` or `bromine-sim.debug` need the new
  ids.
- Run Sim and Debug Sim are in the Project view.
- The simulator, Zig and Ninja download again on the first sim run, since they
  now live in this extension's storage.
- The extension is licensed under GPL-3.0-only. Files with an MPL-2.0 header
  keep that license.
- Bromine Path edits autonomous routes on the field and writes the changes
  into your code. It reads bromine-lib, LemLib and EZ-Template calls, previews
  routes, imports path.jerryio files and exports routes to another library or
  a template.
- Bromine Scope shows your program's output from the brain or the simulator,
  draws routes on the field, and lets you drag views between panes and tabs.
  It does not read bromine-lib telemetry yet.
- `bromine.upload.openTerminal` is replaced by `bromine.upload.afterUpload`,
  which can open the Brain Terminal or Bromine Scope after an upload.
- Path and Scope also run at https://sub1inear.github.io/bromine/.

## Bromine OS 0.0.3

- Named Bromine OS throughout, with a smaller icon.

## Bromine OS 0.0.2

- Icon shrunk to 256 px.

## Bromine OS 0.0.1

- First release.

## Bromine Sim 0.0.2

- The default `robot.json` includes `x`, `y` and `angle`, so the robot starts
  at the left wall, centered vertically and facing into the field.

## Bromine Sim 0.0.1

- First release.
