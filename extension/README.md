# Bromine

Build, upload and simulate PROS projects for the VEX V5. Bromine OS is a
rewritten PROS kernel and command line, and Bromine Sim runs your project on
your computer instead of a brain. The extension is in preview.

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

Each build writes `compile_commands.json`. clangd picks it up on its own, and
the extension points the Microsoft C/C++ extension at it unless you turn
`bromine.configureIntelliSense` off.

Firmware updates and battery medic are not supported. Both need VEX's
`vexcom` tool, which Bromine does not download or run.

## Bromine Sim

Run Sim builds the project for the simulator and starts it. Debug Sim
starts it under CodeLLDB or the Microsoft C/C++ extension. Both are in the
Project view and the editor title bar. The first run downloads the simulator,
Zig and Ninja.

The simulator reads the robot's size, mass, starting pose and devices from
`robot.json` in the project folder. If the file is missing, the extension
offers to create a default one. The
[Bromine Sim repository](https://github.com/sub1inear/bromine-sim) has a
Fusion script that exports `robot.json` from a CAD model.

To compile code only for the simulator or only for the robot, check the
`BROMINE_SIM` macro.

The simulator runs on Windows x64, Linux x64 and macOS on Apple silicon.

### Controls

Bromine Sim accepts any gamepad or the keyboard, including VEX V5 controllers.

#### Robot controls

| V5 | Nintendo | Xbox | PlayStation | Keyboard |
|----|----------|------|-------------|----------|
| Left Stick | Left Stick | Left Stick | Left Stick | WASD |
| Right Stick | Right Stick | Right Stick | Right Stick | IJKL |
| D-Pad | D-Pad | D-Pad | D-Pad | Arrow Keys |
| L1 | L | LB | L1 | Q |
| L2 | ZL | LT | L2 | E |
| R1 | R | RB | R1 | U |
| R2 | ZR | RT | R2 | O |
| A (right) | A | B | Circle | Z |
| B (bottom) | B | A | Cross | X |
| X (top) | X | Y | Triangle | C |
| Y (left) | Y | X | Square | V |
| Power | + / − | Menu / View | Options / Create | P |

#### Simulator controls

| Key | Action |
|-----|--------|
| Esc | Exit |
| ` or ~ | Toggle debug overlay |
| 1 | Practice (default) |
| 2 | Match |
| 3 | Driver skills |
| 4 | Auton skills |
| Space | Start |

The first controller found is the master controller and the second is the
partner. Any others are ignored.

User code cannot be restarted, so there is no restart key. Exit and launch
the simulator again instead.

## License

The extension is licensed under the GNU General Public License version 3
only. Files with a Mozilla Public License 2.0 header stay under that license.
See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for the code and assets
it includes from other projects.

VEX and V5 are trademarks of Innovation First, Inc. This project is not
affiliated with or endorsed by VEX Robotics or Innovation First.
