import "./styles";

import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { render } from "solid-js/web";

import { AddWindow } from "./add/AddWindow";
import { App } from "./App";
import { TauriTransport } from "./engine/tauri";
import { engineGateway } from "./plugins/engineGateway";
import { LimitWindow } from "./limits/LimitWindow";
import { SettingsWindow } from "./settings/SettingsWindow";
import { tauriShell } from "./shell";
import { createClientSettingsFor } from "./settings/apply";

const root = document.getElementById("root");
if (root === null) {
  throw new Error("index.html has no #root element");
}
const label = getCurrentWebviewWindow().label;
render(() => {
  const client = createClientSettingsFor(tauriShell);
  const transport = new TauriTransport();
  if (label === "settings") {
    return <SettingsWindow transport={transport} shell={tauriShell} client={client} pluginsFor={(methods) => engineGateway(transport, methods)} />;
  }
  if (label === "limit") {
    return <LimitWindow transport={transport} shell={tauriShell} />;
  }
  return label === "add" ? <AddWindow transport={transport} shell={tauriShell} /> : <App transport={transport} shell={tauriShell} client={client} />;
}, root);
