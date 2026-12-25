import type { SettingsPatchParams } from "../../engine/rpc.gen";
import type { TypedProxy } from "./hold";
import type { ProxyKeys } from "./keys";

export function isComplete(typed: TypedProxy, keys: ProxyKeys | undefined): boolean {
  const hasHost = typed.host !== undefined || keys?.host !== undefined;
  const hasPort = typed.port !== undefined || keys?.port !== undefined;
  return hasHost && hasPort;
}

/**
 * `undefined` while a host or a port is missing: the engine checks the manual
 * proxy as a whole and refuses each alone. Names only what was typed, never a
 * saved value: a key a policy or variable fixes is refused whatever its value.
 */
export function manualChange(typed: TypedProxy, held: TypedProxy, keys: ProxyKeys | undefined): SettingsPatchParams | undefined {
  const all: TypedProxy = { ...held, ...typed };
  if (!isComplete(all, keys)) {
    return undefined;
  }
  const change: SettingsPatchParams = {};
  if (all.host !== undefined) {
    change["proxy.manual.host"] = all.host;
  }
  if (all.port !== undefined) {
    change["proxy.manual.port"] = all.port;
  }
  if (all.kind !== undefined) {
    change["proxy.manual.type"] = all.kind;
  }
  if (all.isRemoteDns !== undefined) {
    change["proxy.remote_dns"] = all.isRemoteDns;
  }
  return change;
}
