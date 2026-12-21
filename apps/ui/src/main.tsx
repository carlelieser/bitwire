import "./styles";

import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { render } from "solid-js/web";

import { App } from "./App";
import { TauriTransport } from "./engine/tauri";
import { SettingsWindow } from "./settings/SettingsWindow";
import { tauriShell } from "./shell";
import { createClientSettingsFor } from "./settings/apply";

const root = document.getElementById("root");
if (root === null) {
  throw new Error("index.html has no #root element");
}
const isSettings = getCurrentWebviewWindow().label === "settings";
render(() => {
  const client = createClientSettingsFor(tauriShell);
  const transport = new TauriTransport();
  return isSettings ? <SettingsWindow transport={transport} shell={tauriShell} client={client} /> : <App transport={transport} shell={tauriShell} client={client} />;
}, root);
