import { PROTOCOL_VERSION } from "./protocol.ts";

export type VersionCheck = "match" | "update_bitwire" | "update_extension";

/** A higher extension needs a newer Bitwire; a lower one needs a newer extension (A-102 A6). */
export function checkProtocol(hostProtocol: number): VersionCheck {
  if (hostProtocol === PROTOCOL_VERSION) return "match";
  return PROTOCOL_VERSION > hostProtocol ? "update_bitwire" : "update_extension";
}
