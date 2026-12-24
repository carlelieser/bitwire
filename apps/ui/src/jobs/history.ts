// Whether any download was ever added: the engine's answer, or jobs seen
// since; tells the All view's first run from a cleared history.

import { createEffect, createSignal, onCleanup } from "solid-js";

import { createBackoff } from "../detail/retry";
import type { LoadReport } from "../engine/loadFailures";
import type { EngineApi } from "../engine/rpc.gen";

/** `undefined` until the engine answers; a failed read leaves it unknown and is read again on the detail pane's backoff. */
export function createHistory(api: Pick<EngineApi, "engineStatus">, hasJobs: () => boolean, report: LoadReport) {
  const [reported, setReported] = createSignal<boolean | undefined>(undefined);
  const [hasSeenJobs, setSeenJobs] = createSignal(false);
  const nextRetry = createBackoff();
  let timer: ReturnType<typeof setTimeout> | undefined;
  let isStopped = false;
  createEffect(() => {
    if (hasJobs()) {
      setSeenJobs(true);
    }
  });
  const read = () => {
    api.engineStatus().then(
      (status) => {
        setReported(status.hasHadJobs);
        report.recovered();
      },
      (error: unknown) => {
        if (!isStopped) {
          report.failed(error);
          timer = setTimeout(read, nextRetry());
        }
      },
    );
  };
  onCleanup(() => {
    isStopped = true;
    clearTimeout(timer);
  });
  read();
  return (): boolean | undefined => (hasSeenJobs() ? true : reported());
}
