import "@fontsource/ibm-plex-sans/400.css";
import "@fontsource/ibm-plex-sans/500.css";
import "@fontsource/ibm-plex-sans/600.css";
import "@fontsource/ibm-plex-mono/400.css";
import "virtual:bitwire-tokens.css";
import "./components/components.css";
import "./app.css";

import { render } from "solid-js/web";

import { App } from "./App";
import { TauriTransport } from "./engine/tauri";

const root = document.getElementById("root");
if (root === null) {
  throw new Error("index.html has no #root element");
}
render(() => <App transport={new TauriTransport()} />, root);
