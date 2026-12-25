import { momentText } from "../detail/logWording";
import type { ConnectionLimit } from "../engine/rpc.gen";
import type { Busy } from "./model";

const IN_USE = "Connections in use";

const LIMIT_REASONS: Readonly<Record<ConnectionLimit, string>> = {
  host: "Other downloads use Bitwire's connections to this server; details come when it starts",
  global: "Other downloads use all of Bitwire's connections; details come when it starts",
};

export function busyWords(busy: Busy, now: number): { title: string; reason: string } {
  if (busy.kind === "connections") {
    return { title: IN_USE, reason: LIMIT_REASONS[busy.limit] };
  }
  return { title: "Server asked to wait", reason: `Until ${momentText(busy.retryAt, { now })}; the download starts then` };
}
