import * as vscode from "vscode";
import type { OsServices } from "../os/extension";
import { ScopeHost } from "./host";

const USER_PORTS = "v5/user";
const ANY_BRAIN = "v5";
const NOTHING_CONNECTED = "Nothing connected; plug in a brain or a controller.";

interface PortArgument {
  readonly port?: unknown;
}

interface ProgramArgument {
  readonly program?: unknown;
}

function given(value: unknown, key: "port" | "program"): string | undefined {
  if (typeof value !== "object" || value === null) {
    return undefined;
  }
  const field = (value as PortArgument & ProgramArgument)[key];
  return typeof field === "string" && field !== "" ? field : undefined;
}

export function activate(context: vscode.ExtensionContext, os: OsServices): void {
  const host = new ScopeHost(context, {
    cli: os.cli,
    cliReady: os.cliReady,
    log: os.log,
    project: () => os.projects.active?.root.fsPath,
  });

  const choosePort = async (argument: unknown): Promise<string | undefined> => {
    const port = given(argument, "port");
    if (port) {
      return port;
    }
    await os.cliReady();
    if ((await os.devices.ports(USER_PORTS)).length === 0) {
      void vscode.window.showInformationMessage(NOTHING_CONNECTED);
      return undefined;
    }
    const chosen = await os.devices.choose(USER_PORTS);
    return chosen ? (chosen[0] ?? ANY_BRAIN) : undefined;
  };

  context.subscriptions.push(
    host,
    vscode.commands.registerCommand("bromine.scope.open", () => host.open(null)),
    vscode.commands.registerCommand("bromine.scope.brain", async (argument: unknown) => {
      const port = await choosePort(argument);
      if (port) {
        await host.open({ kind: "brain", port });
      }
    }),
    vscode.commands.registerCommand("bromine.scope.program", async (argument: unknown) => {
      const program = given(argument, "program");
      if (program) {
        await host.open({ kind: "program", program });
      }
    }),
  );
}
