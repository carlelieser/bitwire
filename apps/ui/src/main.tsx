import "@fontsource/ibm-plex-sans/400.css";
import "@fontsource/ibm-plex-sans/500.css";
import "@fontsource/ibm-plex-sans/600.css";
import "@fontsource/ibm-plex-mono/400.css";
import "virtual:bitwire-tokens.css";
import "./components/components.css";
import "./components/choices.css";
import "./app.css";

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
