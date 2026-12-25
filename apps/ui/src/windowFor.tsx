// The window a webview label names, with the engine's plugins in each window
// that shows them: the main window, the add window and Settings all read the
// plugin list through the one gateway (A-103), so a reconnect reads it again
// in every one (#441).

import type { JSX } from "solid-js";

import { AddWindow } from "./add/AddWindow";
import { App } from "./App";
import type { EngineTransport } from "./engine/transport";
import { LimitWindow } from "./limits/LimitWindow";
import { engineGateway } from "./plugins/engineGateway";
import type { ClientSettingsStore } from "./settings/client";
import { SettingsWindow } from "./settings/SettingsWindow";
import type { Shell } from "./shell";

export interface WindowDeps {
  transport: EngineTransport;
  shell: Shell;
  client: ClientSettingsStore;
}

export function windowFor(label: string, { transport, shell, client }: WindowDeps): JSX.Element {
  const pluginsFor = (methods: readonly string[]) => engineGateway(transport, methods);
  if (label === "settings") {
    return <SettingsWindow transport={transport} shell={shell} client={client} pluginsFor={pluginsFor} />;
  }
  if (label === "limit") {
    return <LimitWindow transport={transport} shell={shell} />;
  }
  return label === "add" ? <AddWindow transport={transport} shell={shell} pluginsFor={pluginsFor} /> : <App transport={transport} shell={shell} client={client} pluginsFor={pluginsFor} />;
}
