// Keeps the tray's Plugins submenu current from the window's plugin list.
// A window whose engine has no plugins tells the shell nothing, so the tray
// stays as it is without them.

import { createEffect, onCleanup } from "solid-js";

import { toasts } from "../components";
import type { Shell } from "../shell";
import type { Plugins } from "./context";
import { contributors } from "./surfaces";
import { TrayPlugins, trayMenu } from "./tray";

export function followTray(plugins: Plugins | undefined, shell: Pick<Shell, "setTrayPlugins" | "onTrayPluginAction">): void {
  if (plugins === undefined || !plugins.gateway.isAvailable) {
    return;
  }
  const tray = new TrayPlugins({ publish: shell.setTrayPlugins, run: (call) => void plugins.runner.run(call), toast: (message) => void toasts.show({ message }) });
  createEffect(() => void tray.update(trayMenu(contributors(plugins.entries()))));
  onCleanup(shell.onTrayPluginAction((token) => tray.choose(token)));
}
