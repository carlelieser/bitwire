// The stored manual proxy a held value was made against (#533): the four
// fields a held value can contradict.

import type { SettingsPatchParams } from "../../engine/rpc.gen";
import type { ProxyKeys } from "./keys";

export type Snapshot = Pick<ProxyKeys, "host" | "port" | "kind" | "isRemoteDns">;

export function snapshotOf(keys: ProxyKeys | undefined): Snapshot | undefined {
  return keys === undefined ? undefined : { host: keys.host, port: keys.port, kind: keys.kind, isRemoteDns: keys.isRemoteDns };
}

export function isSameSnapshot(first: Snapshot | undefined, second: Snapshot | undefined): boolean {
  if (first === undefined || second === undefined) {
    return first === second;
  }
  return first.host === second.host && first.port === second.port && first.kind === second.kind && first.isRemoteDns === second.isRemoteDns;
}

/** What the stored proxy reads once `changes` is saved over `snapshot`. */
export function afterChange(snapshot: Snapshot | undefined, changes: SettingsPatchParams): Snapshot | undefined {
  if (snapshot === undefined) {
    return undefined;
  }
  return {
    host: changes["proxy.manual.host"] ?? snapshot.host,
    port: changes["proxy.manual.port"] ?? snapshot.port,
    kind: changes["proxy.manual.type"] ?? snapshot.kind,
    isRemoteDns: changes["proxy.remote_dns"] ?? snapshot.isRemoteDns,
  };
}
