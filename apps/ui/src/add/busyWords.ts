import { momentText } from "../detail/logWording";
import type { ConnectionLimit } from "../engine/rpc.gen";
import { message } from "../i18n";
import type { Busy } from "./model";

const LIMIT_REASON_IDS: Readonly<Record<ConnectionLimit, string>> = {
  host: "add-busy-host",
  global: "add-busy-global",
};

export function busyWords(busy: Busy, now: number): { title: string; reason: string } {
  if (busy.kind === "connections") {
    return { title: message("add-busy-connections-in-use"), reason: message(LIMIT_REASON_IDS[busy.limit]) };
  }
  return { title: message("add-busy-wait"), reason: message("add-busy-wait-until", { until: momentText(busy.retryAt, { now }) }) };
}
