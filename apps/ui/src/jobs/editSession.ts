// The edit sheet's jobs: read by id when it opens, then kept current from
// the engine's events for those ids.

import { createSignal, onCleanup } from "solid-js";

import { toasts, type ToastQueue } from "../components/toasts";
import type { EngineApi, JobView } from "../engine/rpc.gen";
import type { EngineNotification, EngineTransport } from "../engine/transport";
import { allGoneText, readFailedText, readJobsById } from "./byId";

/** The field the edit sheet opens on. */
export type EditFocus = "name" | "checksum";

/** The job an event carries for the list, when it carries one. */
function carried(notification: EngineNotification): JobView | undefined {
  const params = notification.params as { job?: JobView };
  const isUpdate = notification.method === "job.added" || notification.method === "job.updated" || notification.method === "job.state";
  return isUpdate ? params.job : undefined;
}

function sameJobs(before: readonly JobView[] | null, after: readonly JobView[] | null): boolean {
  return before === after || (before !== null && after !== null && before.length === after.length && before.every((job, index) => job === after[index]));
}

/** The jobs the sheet is about while it is open, as the engine has them now, and those it lost, which stay as last seen. */
export function createEdit(api: Pick<EngineApi, "jobList">, transport: Pick<EngineTransport, "listen">, queue: ToastQueue = toasts) {
  const [jobs, setJobs] = createSignal<readonly JobView[] | null>(null, { equals: sameJobs });
  const [gone, setGone] = createSignal<readonly string[]>([]);
  const [focus, setFocus] = createSignal<EditFocus>("name");
  const held = new Map<string, JobView>();
  let order: readonly string[] = [];
  /** Counts the opens and closes, so an answer to an older one is dropped. */
  let turn = 0;
  let isOpening = false;
  let rereading: Promise<void> = Promise.resolve();
  /** A resync came while the first read was out, so its answer may lack what was lost. */
  let isRereadWanted = false;
  const publish = () => setJobs(order.flatMap((id) => held.get(id) ?? []));
  const apply = (notification: EngineNotification) => {
    if (notification.method === "events.resync") {
      isRereadWanted = isOpening;
      rereading = reread();
      return;
    }
    const job = carried(notification);
    if (job !== undefined && held.has(job.id)) {
      held.set(job.id, job);
      publish();
    } else if (notification.method === "job.removed") {
      lose((notification.params as { id: string }).id);
    }
  };
  const lose = (id: string) => {
    if (held.has(id) && !gone().includes(id)) {
      setGone([...gone(), id]);
    }
  };
  const reread = async () => {
    const mine = turn;
    if (order.length === 0) {
      return;
    }
    const wanted = order;
    try {
      const read = await readJobsById(api, wanted);
      if (mine === turn) {
        read.forEach((job) => held.set(job.id, job));
        wanted.filter((id) => !read.some((job) => job.id === id)).forEach(lose);
        publish();
      }
    } catch (error) {
      queue.show({ message: readFailedText("read", wanted.length, error) });
    }
  };
  onCleanup(transport.listen(apply));
  const open = async (ids: string[], field: EditFocus) => {
    const mine = ++turn;
    isOpening = true;
    isRereadWanted = false;
    try {
      const read = await readJobsById(api, ids);
      if (mine !== turn) {
        return;
      }
      isOpening = false;
      if (read.length === 0) {
        queue.show({ message: allGoneText("edit") });
        return;
      }
      held.clear();
      read.forEach((job) => held.set(job.id, job));
      order = read.map((job) => job.id);
      setFocus(field);
      setGone([]);
      publish();
      if (isRereadWanted) {
        await reread();
      }
    } catch (error) {
      if (mine === turn) {
        isOpening = false;
        queue.show({ message: readFailedText("edit", ids.length, error) });
      }
    }
  };
  return {
    jobs,
    gone,
    focus,
    /** Settles when the read a resync started has been applied. */
    settled: () => rereading,
    ask: (ids: string[]) => open(ids, "name"),
    askChecksum: (ids: string[]) => open(ids, "checksum"),
    close: () => {
      turn += 1;
      isOpening = false;
      order = [];
      held.clear();
      setGone([]);
      setJobs(null);
    },
  };
}
