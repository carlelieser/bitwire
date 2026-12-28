import { toasts, type ToastQueue } from "../components/toasts";
import { reasonOf } from "../engine/errors";
import { message, sentence } from "../i18n";
import type { EngineApi, JobView } from "../engine/rpc.gen";
import { parseInputs } from "./model";
import { pickQueue, QUEUE_KEY } from "./queues";
import type { AddSession } from "./session";

export function singleLink(text: string): string | undefined {
  const parsed = parseInputs(text);
  const [only] = parsed.inputs;
  return parsed.inputs.length === 1 && parsed.rejected.length === 0 ? only : undefined;
}

export interface QuickAdd {
  api: EngineApi;
  storage: Pick<Storage, "getItem">;
}

/** `undefined` when the link is already a job, which only the dialog can ask about. */
export async function quickAdd(deps: QuickAdd, input: string): Promise<JobView | undefined> {
  const { queues } = await deps.api.queueList();
  const queue = pickQueue(queues, deps.storage.getItem(QUEUE_KEY));
  const options = queue === undefined ? {} : { queue: queue.id };
  const added = await deps.api.jobAdd({ inputs: [input], options, onDuplicate: "skip" });
  return added.jobs[0];
}

export interface Routing extends QuickAdd {
  session: AddSession;
  isSkipping: () => boolean;
  toasts?: ToastQueue;
}

export function routeToAdd(deps: Routing): (text: string) => Promise<void> {
  const queue = deps.toasts ?? toasts;
  const confirm = (job: JobView) =>
    queue.show({
      message: message("add-added", { name: job.name }),
      action: { label: message("add-undo"), onClick: () => void undo(deps.api, job, queue) },
    });
  return async (text) => {
    const input = singleLink(text);
    if (!deps.isSkipping() || input === undefined || deps.session.isOpen()) {
      deps.session.offer(text);
      return;
    }
    try {
      const job = await quickAdd(deps, input);
      if (job === undefined) {
        deps.session.open(text);
      } else {
        confirm(job);
      }
    } catch {
      // Whatever kept the link from being added, the dialog shows it and asks.
      deps.session.open(text);
    }
  };
}

async function undo(api: EngineApi, job: JobView, queue: ToastQueue): Promise<void> {
  try {
    await api.jobRemove({ ids: [job.id] });
  } catch (error) {
    queue.show({ message: sentence("add-undo-failed", { name: job.name, reason: reasonOf(error) }) });
  }
}
