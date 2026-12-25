// What the sidebar does with queues: the context menu, the edit sheet, the
// delete question, and moves, each sent to the engine.

import { createSignal } from "solid-js";

import type { MenuAnchor } from "../components";
import { toasts, type ToastQueue } from "../components/toasts";
import type { EngineApi, QueueMoveParams, QueueView } from "../engine/rpc.gen";
import { isOutcomeUnknown, reasonOf, unknownOutcome } from "../engine/errors";
import type { QueueAction } from "./queueMenu";
import { createParams, type QueueDraft, updateParams } from "./queueForm";
import type { SidebarState } from "./state";

/** The sheet is open for a new queue (`queue` absent) or an existing one. */
export interface Editing {
  queue?: QueueView;
}

export function createQueueControls(api: EngineApi, sidebar: SidebarState, notices: ToastQueue = toasts) {
  const [menu, setMenu] = createSignal<{ queue: QueueView; anchor: MenuAnchor } | null>(null);
  const [editing, setEditing] = createSignal<Editing | null>(null);
  const [deleting, setDeleting] = createSignal<QueueView | null>(null);
  const failed = (what: string) => (error: unknown) => {
    notices.show({ message: `Bitwire couldn't ${what}: ${reasonOf(error)}` });
  };
  const run = (action: QueueAction, queue: QueueView) => {
    const id = { id: queue.id };
    switch (action) {
      case "edit":
        return setEditing({ queue });
      case "pause":
        return void api.queuePause(id).catch(failed(`pause the queue ${queue.name}`));
      case "resume":
        return void api.queueResume(id).catch(failed(`resume the queue ${queue.name}`));
      case "delete":
        return setDeleting(queue);
    }
  };
  /** Why the engine refused to delete `queue`, for the question to show, or `undefined` when it did. */
  const remove = (queue: QueueView): Promise<string | undefined> =>
    api.queueRemove({ id: queue.id }).then(
      () => undefined,
      (error: unknown) => (isOutcomeUnknown(error) ? unknownOutcome() : `Bitwire couldn't delete the queue ${queue.name}: ${reasonOf(error)}`),
    );
  const move = (params: QueueMoveParams, name: string) =>
    api.queueMove(params).then((result) => sidebar.setQueues(result.queues), failed(`move the queue ${name}`));
  /** Creates or changes the queue, sending nothing when nothing changed; rejects with the engine's reason. */
  const save = (queue: QueueView | undefined, draft: QueueDraft): Promise<QueueView> => {
    if (queue === undefined) {
      return api.queueCreate(createParams(draft));
    }
    const params = updateParams(queue, draft);
    return Object.keys(params).length === 1 ? Promise.resolve(queue) : api.queueUpdate(params);
  };
  return { menu, setMenu, editing, setEditing, deleting, setDeleting, run, remove, move, save };
}

export type QueueControls = ReturnType<typeof createQueueControls>;
