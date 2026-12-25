// The proxy settings (FEATURES F-2.5) as one value, so a window that reads
// them for any reason reads them the same way.

import type { ProxyKind, ProxyMode, SettingsView } from "../engine/rpc.gen";

export interface ProxyKeys {
  mode: ProxyMode;
  kind: ProxyKind;
  /** Absent until a host is set. */
  host: string | undefined;
  /** Absent until a port is set. */
  port: number | undefined;
  isRemoteDns: boolean;
  bypass: readonly string[];
}

/** The `proxy.*` keys of `settings` the window shows. */
export function proxyKeysOf(settings: SettingsView): ProxyKeys {
  return {
    mode: settings["proxy.mode"],
    kind: settings["proxy.manual.type"],
    host: settings["proxy.manual.host"],
    port: settings["proxy.manual.port"],
    isRemoteDns: settings["proxy.remote_dns"],
    bypass: settings["proxy.bypass"],
  };
}
