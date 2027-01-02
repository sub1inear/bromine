# Bromine

Build, upload and simulate PROS projects for the VEX V5, and edit autonomous
routes on the field. Bromine OS is a rewritten PROS kernel and command line,
Bromine Sim runs your project on your computer instead of a brain, and Bromine
Path writes routes into your code. The extension is in preview.

## Bromine OS

Bromine OS works with existing PROS projects. To move a project to the
Bromine OS kernel, click Switch to Bromine OS on the kernel in the Templates
view.

On first start the extension downloads the `bromine` command line tool and the
ARM toolchain into its own storage. You do not need Python, an installer or
any PATH changes. To use your own build of the tool, set `bromine.cli.path`.

Build, Upload, Build & Upload, Run, Stop and Clean are in the Project view and
the editor title bar. Build is Ctrl+Alt+B, Upload is Ctrl+Alt+U and Build &
Upload is Ctrl+Alt+M (Cmd+Alt on macOS).

The Brain view shows each connected V5 with its VEXos version, team number
and robot name, which you can edit in place. It lists the programs on the
brain, and from there you can run or remove one, open the brain terminal or
take a screenshot of the brain screen.

The brain terminal prints errors in red. When a program crashes, the addresses
it prints open the matching source line, and the report stays in the Crashes
view.

The Templates view searches, installs, updates and removes templates from the
PROS and Bromine OS depots, including LemLib and EZ-Template.

Each build writes `compile_commands.json`. If the file is missing, or the
project's kernel, templates or makefiles changed since it was written, the
build compiles every file and writes it again from scratch. clangd picks it up
on its own, and the extension points the Microsoft C/C++ extension at it
unless you turn `bromine.configureIntelliSense` off.

Firmware updates and battery medic are not supported. Both need VEX's
`vexcom` tool, which Bromine does not download or run.

## Bromine Sim

Run Sim builds the project for the simulator and starts it. Debug Sim
starts it under CodeLLDB or the Microsoft C/C++ extension. Both are in the
Project view and in the editor title bar, where Run Sim is the monitor with a
play arrow and Debug Sim the bug with a play arrow. The first run downloads
the simulator, Zig and Ninja. With several projects in the workspace, the
simulator runs the one selected in the status bar.

The simulator reads the robot's size, mass, starting pose and devices from
`robot.json` in the project folder. If the file is missing, the extension
creates a default one and opens it. The
[Bromine Sim repository](https://github.com/sub1inear/bromine-sim) has a
Fusion script that exports `robot.json` from a CAD model.

To compile code only for the simulator or only for the robot, check the
`BROMINE_SIM` macro.

The simulator runs on Windows x64, Linux x64 and macOS (Apple silicon and Intel).

### Controls

Bromine Sim accepts the keyboard and any gamepad, including VEX V5 controllers.

#### Robot controls

| V5          | Nintendo    | Xbox        | PlayStation      | Keyboard   |
| ----------- | ----------- | ----------- | ---------------- | ---------- |
| Left Stick  | Left Stick  | Left Stick  | Left Stick       | WASD       |
| Right Stick | Right Stick | Right Stick | Right Stick      | IJKL       |
| D-Pad       | D-Pad       | D-Pad       | D-Pad            | Arrow Keys |
| L1          | L           | LB          | L1               | Q          |
| L2          | ZL          | LT          | L2               | E          |
| R1          | R           | RB          | R1               | U          |
| R2          | ZR          | RT          | R2               | O          |
| A (right)   | A           | B           | Circle           | Z          |
| B (bottom)  | B           | A           | Cross            | X          |
| X (top)     | X           | Y           | Triangle         | C          |
| Y (left)    | Y           | X           | Square           | V          |
| Power       | + / −       | Menu / View | Options / Create | P          |

#### Simulator controls

| Key    | Action               |
| ------ | -------------------- |
| Esc    | Exit                 |
| ` or ~ | Toggle debug overlay |
| 1      | Practice (default)   |
| 2      | Match                |
| 3      | Driver skills        |
| 4      | Auton skills         |
| Space  | Start                |

The first controller found is the master controller and the second is the
partner. Any others are ignored.

User code cannot be restarted, so there is no restart key. Exit and launch
the simulator again instead.

## Bromine Path

Bromine Path edits autonomous routes on a picture of the field. A route is a
function in your project whose body calls motion functions such as
`chassis.moveTo(...)`. Path reads Bromine Lib, LemLib and EZ-Template calls
and picks the library from the templates installed in the project.

Run Open Path, or click Open in Bromine Path above a route function, then pick
a route or create one. Creating a route adds a new function to a source file.
Drag a waypoint or change a heading or distance, and Path rewrites those
numbers in your code and leaves the rest of the function alone. When a call's
arguments are computed in code, Path shows that segment but does not change
it.

The play button previews the route. Path can also add the paths from a
path.jerryio file to a route, and export a route as code for another library
or for your own `.path-template.json` template.

## Bromine Scope

Bromine Scope shows what your program prints. It reads from the brain over USB
or the controller radio, or from the simulator. Open it with the Scope button
on a device card in the Bromine view or with Sim in Scope. To open it after
every upload, set `bromine.upload.afterUpload` to `scope`. Telemetry from
Bromine Lib comes later.

Views sit in tabs and split panes. Drag a view by its header onto another view
to move it there, or onto a tab to move it to that tab. Tabs can be dragged to
reorder them. The Field view can draw any route in the project.

## In a browser

Path and Scope also run at https://sub1inear.github.io/bromine/ without a
project. Pick a library, draw a route and copy the code into your project, or
paste a route in to edit it. Nothing is uploaded; the code stays in your
browser. Scope there can show the routes you made in Path, and a view can open
in its own window.

## License

The extension is licensed under the GNU General Public License version 3
only. Files with a Mozilla Public License 2.0 header stay under that license.
See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for the code and assets
it includes from other projects.

VEX and V5 are trademarks of Innovation First, Inc. This project is not
affiliated with or endorsed by VEX Robotics or Innovation First.
