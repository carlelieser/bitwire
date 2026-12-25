// Whether any download was ever added: the engine's answer, or jobs seen
// since; tells the All view's first run from a cleared history.

import { createEffect, createSignal, onCleanup } from "solid-js";

import { createBackoff } from "../detail/retry";
import { isStale } from "../engine/errors";
import type { LoadReport } from "../engine/loadFailures";
import { ReadOrder } from "../engine/readOrder";
import type { EngineApi } from "../engine/rpc.gen";
import type { EngineTransport } from "../engine/transport";

export interface HistoryEngine {
  api: Pick<EngineApi, "engineStatus">;
  transport: Pick<EngineTransport, "listen">;
}

/** `undefined` until the engine answers; a failed read leaves it unknown and is read again on the detail pane's backoff, and at once when the engine asks for a fresh read while it has not answered. */
export function createHistory(engine: HistoryEngine, hasJobs: () => boolean, report: LoadReport) {
  const [reported, setReported] = createSignal<boolean | undefined>(undefined);
  const [hasSeenJobs, setSeenJobs] = createSignal(false);
  const nextRetry = createBackoff();
  const order = new ReadOrder();
  let timer: ReturnType<typeof setTimeout> | undefined;
  let isStopped = false;
  createEffect(() => {
    if (hasJobs()) {
      setSeenJobs(true);
    }
  });
  const read = () => {
    clearTimeout(timer);
    const mine = order.begin();
    engine.api.engineStatus().then(
      (status) => {
        if (!isStopped && order.answers(mine)) {
          clearTimeout(timer);
          setReported(status.hasHadJobs);
          report.recovered();
        }
      },
      (error: unknown) => {
        // One lost with an older connection: the reconnection's `events.resync` reads again (#438).
        if (!isStopped && order.fails(mine) && !isStale(error)) {
          report.failed(error);
          clearTimeout(timer);
          timer = setTimeout(read, nextRetry());
        }
      },
    );
  };
  onCleanup(engine.transport.listen((notification) => notification.method === "events.resync" && reported() === undefined && read()));
  onCleanup(() => {
    isStopped = true;
    clearTimeout(timer);
  });
  read();
  return (): boolean | undefined => (hasSeenJobs() ? true : reported());
}
