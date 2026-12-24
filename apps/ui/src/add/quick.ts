// Quick add (FEATURES §5 "Quick add"): with *Skip the add dialog* on, one
// new link from a paste or a drop is added with the usual defaults, and a
// toast confirms it.

import { toasts, type ToastQueue } from "../components/toasts";
import { reasonOf } from "../engine/errors";
import type { EngineApi, JobView } from "../engine/rpc.gen";
import { parseInputs } from "./model";
import { pickQueue, QUEUE_KEY } from "./queues";
import type { AddSession } from "./session";

/** The one link in the text, when that is all it holds. */
export function singleLink(text: string): string | undefined {
  const parsed = parseInputs(text);
  const [only] = parsed.inputs;
  return parsed.inputs.length === 1 && parsed.rejected.length === 0 ? only : undefined;
}

export interface QuickAdd {
  api: EngineApi;
  storage: Pick<Storage, "getItem">;
}

/** The new job; `undefined` when the link is already a job, which only the dialog can ask about. */
export async function quickAdd(deps: QuickAdd, input: string): Promise<JobView | undefined> {
  const { duplicates } = await deps.api.jobCheckDuplicates({ inputs: [input] });
  if (duplicates[0]?.kind !== "fresh") {
    return undefined;
  }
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

/** What a paste or a drop does: add one new link at once when skipping the dialog, else open the dialog with it. */
export function routeToAdd(deps: Routing): (text: string) => Promise<void> {
  const queue = deps.toasts ?? toasts;
  const confirm = (job: JobView) =>
    queue.show({
      message: `Added ${job.name}`,
      action: { label: "Undo", onClick: () => void undo(deps.api, job, queue) },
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
    queue.show({ message: `Bitwire couldn't undo adding ${job.name}: ${reasonOf(error)}` });
  }
}
