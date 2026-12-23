// What a row says when the engine sent no probe (FEATURES §5 "Add dialog":
// Server's connections in use, All connections in use, Server asked to wait).

import { momentText } from "../detail/logWording";
import type { ConnectionLimit } from "../engine/rpc.gen";
import type { Busy } from "./model";

const IN_USE = "Connections in use";

const LIMIT_REASONS: Readonly<Record<ConnectionLimit, string>> = {
  host: "Other downloads use this server's connections; details come when it starts",
  global: "Other downloads use all of Bitwire's connections; details come when it starts",
};

/** The row's status and its second line; `now` (Unix seconds) decides whether the time names its date. */
export function busyWords(busy: Busy, now: number): { title: string; reason: string } {
  if (busy.kind === "connections") {
    return { title: IN_USE, reason: LIMIT_REASONS[busy.limit] };
  }
  return { title: "Host busy", reason: `The server asked to wait until ${momentText(busy.retryAt, { now })}. The download starts after that.` };
}
