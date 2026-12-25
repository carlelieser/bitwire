// The Proxies section's entry in the catalogue. Its labels come from the
// string catalogue, so it is built when the window asks for the sections,
// after the window's language is set.

import { message } from "../../i18n";
import type { Section } from "../catalog";

export function proxiesSection(): Section {
  return {
    id: "proxies",
    label: message("settings-proxies"),
    settings: {
      mode: message("settings-proxy-mode"),
      type: message("settings-proxy-type"),
      host: message("settings-proxy-host"),
      port: message("settings-proxy-port"),
      remoteDns: message("settings-proxy-remote-dns"),
      bypass: message("settings-proxy-bypass"),
    },
  };
}
