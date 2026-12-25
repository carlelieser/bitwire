// The change a typed host or port makes to the manual proxy.

import type { SettingsPatchParams } from "../../engine/rpc.gen";
import type { TypedProxy } from "./hold";
import type { ProxyKeys } from "./keys";

/**
 * The change a typed host or port makes, or `undefined` while the other is still
 * missing: a manual proxy is saved as one host and port, or the engine, which
 * checks the whole, refuses each alone.
 */
export function manualChange(typed: TypedProxy, pending: TypedProxy, keys: ProxyKeys | undefined): SettingsPatchParams | undefined {
  const host = typed.host ?? pending.host ?? keys?.host;
  const port = typed.port ?? pending.port ?? keys?.port;
  if (host === undefined || port === undefined) {
    return undefined;
  }
  const isSaved = keys?.host !== undefined && keys.port !== undefined;
  const sent = isSaved ? typed : { host, port };
  const change: SettingsPatchParams = {};
  if (sent.host !== undefined) {
    change["proxy.manual.host"] = sent.host;
  }
  if (sent.port !== undefined) {
    change["proxy.manual.port"] = sent.port;
  }
  return change;
}
