// The scenarios of Settings → Proxies.

import type { SettingSource, SettingsView } from "../engine/rpc.gen";
import type { Scenario } from "./scenario";
import { type SettingsValues, sampleSettings } from "./settings";

type ProxyValues = Partial<Pick<SettingsValues, "proxy.mode" | "proxy.manual.type" | "proxy.manual.host" | "proxy.manual.port" | "proxy.remote_dns" | "proxy.bypass">>;

/** The sample settings with `values` for the proxy keys, each set by `source`. */
function withProxy(values: ProxyValues, source: SettingSource): () => SettingsView {
  return () => {
    const settings = sampleSettings();
    const fixed = Object.fromEntries(Object.keys(values).map((key) => [key, source]));
    return { ...settings, ...values, sources: { ...settings.sources, ...fixed } };
  };
}

const MANUAL: ProxyValues = {
  "proxy.mode": "manual",
  "proxy.manual.type": "socks5",
  "proxy.manual.host": "proxy.example.com",
  "proxy.manual.port": 1080,
  "proxy.remote_dns": true,
  "proxy.bypass": ["files.example.com", "*.lan", "10.0.0.0/8"],
};

/** The scenarios built on `base`, a scenario with everything in it. */
export function proxyScenarios(base: Scenario) {
  return {
    proxies: {
      ...base,
      description:
        "Settings → Proxies (`window=settings&section=proxies`) at its defaults: Mode is System, which the engine does not read yet, so its line says downloads connect directly. The fake engine refuses as the real one does: Manual with no host or port (the section holds the choice and says what is missing), a host that is not one, a port outside 1 to 65535, a blocked port such as 6000 or 25, a bypass line that is none of the four forms, and more than 256 bypass entries.",
    },
    "proxies-manual": {
      ...base,
      description: "Settings → Proxies with a SOCKS5 proxy set in the window: Type, Host, Port, Resolve DNS through proxy, and a Bypass list of a host, a *.domain, and a range.",
      settings: withProxy(MANUAL, { layer: "stored" }),
    },
    "proxies-policy": {
      ...base,
      description: "Settings → Proxies with the managed policy fixing the mode, the proxy, and the bypass list: every control is disabled and says the organization's policy sets it.",
      settings: withProxy(MANUAL, { layer: "policy", origin: "/etc/bitwire/policy.toml" }),
    },
    "proxies-variable": {
      ...base,
      description: "Settings → Proxies with a variable setting the mode to None: the other rows are hidden, and Mode says which variable sets it.",
      settings: withProxy({ "proxy.mode": "none" }, { layer: "environment", origin: "BITWIRE_PROXY_MODE" }),
    },
    "proxies-variable-manual": {
      ...base,
      description:
        "Settings → Proxies with a variable setting the mode to Manual while no host or port is set: Mode is disabled, Host and Port are editable, and the section saves the two together once both are valid.",
      settings: withProxy({ "proxy.mode": "manual" }, { layer: "environment", origin: "BITWIRE_PROXY_MODE" }),
    },
    "proxies-variable-host": {
      ...base,
      description: "Settings → Proxies with a variable setting the mode to Manual and the host, while no port is set: Mode and Host are disabled, Port is editable, and a port typed is saved alone.",
      settings: withProxy({ "proxy.mode": "manual", "proxy.manual.host": "proxy.example.com" }, { layer: "environment", origin: "BITWIRE_PROXY_MODE" }),
    },
  } satisfies Record<string, Scenario>;
}
