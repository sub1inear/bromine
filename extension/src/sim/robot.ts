import * as vscode from "vscode";
import * as fs from "fs";
import * as path from "path";

const defaultRobot = {
  version: 1,
  width: 18.0,
  height: 18.0,
  mass: 18.0,
  x: -61.0,
  y: 0.0,
  angle: 90.0,
  devices: [],
};

export async function ensureRobotConfig(project: string): Promise<void> {
  const robotPath = path.join(project, "robot.json");
  if (fs.existsSync(robotPath)) {
    return;
  }
  await fs.promises.writeFile(robotPath, JSON.stringify(defaultRobot, null, 4) + "\n");
  await vscode.window.showTextDocument(vscode.Uri.file(robotPath), { preview: false });
}
