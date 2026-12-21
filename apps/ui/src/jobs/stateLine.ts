// The state as the State column and the detail header word it: a waiting
// job counts down to its retry, so the line follows the retry clock.

import type { JobView } from "../engine/rpc.gen";
import { stateText } from "./format";
import { type RetryClock, retryClock, watchWhile } from "./retryClock";

export function createStateLine(job: () => Pick<JobView, "state" | "pausedReason" | "error" | "retryAt">, clock: RetryClock = retryClock) {
  const isWaiting = () => job().state === "waiting";
  watchWhile(isWaiting, clock);
  return () => stateText(job(), isWaiting() ? clock.now() : undefined);
}
