import "./styles";

import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { render } from "solid-js/web";

import { localeFromAddress, startLocale } from "./i18n";
import { TauriTransport } from "./engine/tauri";
import { tauriShell } from "./shell";
import { createClientSettingsFor } from "./settings/apply";
import { windowFor } from "./windowFor";

const root = document.getElementById("root");
if (root === null) {
  throw new Error("index.html has no #root element");
}
startLocale({ locale: localeFromAddress(location.search) }, document.documentElement);
const label = getCurrentWebviewWindow().label;
render(() => windowFor(label, { transport: new TauriTransport(), shell: tauriShell, client: createClientSettingsFor(tauriShell) }), root);
