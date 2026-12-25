// The change a typed host, port, type, or Resolve DNS makes to the manual proxy.

import type { SettingsPatchParams } from "../../engine/rpc.gen";
import type { TypedProxy } from "./hold";
import type { ProxyKeys } from "./keys";

const SETTING_OF = {
  host: "proxy.manual.host",
  port: "proxy.manual.port",
  kind: "proxy.manual.type",
  isRemoteDns: "proxy.remote_dns",
} as const;

/** Whether the proxy has a host and a port, saved or in `typed`. */
export function isComplete(typed: TypedProxy, keys: ProxyKeys | undefined): boolean {
  const hasHost = typed.host !== undefined || keys?.host !== undefined;
  const hasPort = typed.port !== undefined || keys?.port !== undefined;
  return hasHost && hasPort;
}

/**
 * The change the held values and the one just typed make, or `undefined` while a
 * host or a port is still missing: a manual proxy is saved as one host and port,
 * or the engine, which checks the whole, refuses each alone. It names only what
 * was typed, never a saved value: a key a policy or variable fixes is refused
 * whatever its value.
 */
export function manualChange(typed: TypedProxy, held: TypedProxy, keys: ProxyKeys | undefined): SettingsPatchParams | undefined {
  const all: TypedProxy = { ...held, ...typed };
  if (!isComplete(all, keys)) {
    return undefined;
  }
  const change: Record<string, unknown> = {};
  for (const [name, setting] of Object.entries(SETTING_OF)) {
    const value = all[name as keyof TypedProxy];
    if (value !== undefined) {
      change[setting] = value;
    }
  }
  return change as SettingsPatchParams;
}
