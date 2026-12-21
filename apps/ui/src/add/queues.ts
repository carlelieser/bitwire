// The add dialog's queue choice: the engine's queues, the last pick kept
// across opens, and what the pick means for the folder field (FEATURES §5
// "Add dialog").

import { createMemo, createSignal } from "solid-js";

import type { EngineApi, QueueView } from "../engine/rpc.gen";
import { reasonOf } from "../engine/errors";

export const QUEUE_KEY = "add-dialog-queue";

/** The preset queue, else the remembered one, while it exists; else the default one. */
export function pickQueue(queues: readonly QueueView[], remembered: string | null, preset?: string): QueueView | undefined {
  const find = (id: string | null | undefined) => queues.find((queue) => queue.id === id);
  return find(preset) ?? find(remembered) ?? queues.find((queue) => queue.isDefault);
}

/** What the folder field says when it holds no folder: the queue's folder, else the default. */
export function folderSource(folder: string, queue: QueueView | undefined): string {
  if (folder.trim() !== "") {
    return "";
  }
  return queue?.directory === undefined ? "Default folder" : `From queue ${queue.name}`;
}

/** `preset` is picked for this opening only; only the user's own pick is remembered. */
export function createQueues(api: EngineApi, storage: Pick<Storage, "getItem" | "setItem">, preset?: string) {
  const [list, setList] = createSignal<QueueView[]>([]);
  const [picked, setPicked] = createSignal<string | undefined>(undefined);
  const [failure, setFailure] = createSignal<string | undefined>(undefined);
  const selected = createMemo(() => list().find((queue) => queue.id === picked()));
  const load = () =>
    api.queueList().then(
      (result) => {
        setList(result.queues);
        setPicked(pickQueue(result.queues, storage.getItem(QUEUE_KEY), preset)?.id);
        setFailure(undefined);
      },
      (error: unknown) => {
        setFailure(reasonOf(error));
      },
    );
  const select = (id: string) => {
    setPicked(id);
    storage.setItem(QUEUE_KEY, id);
  };
  const loaded = load();
  /** The selected queue's id once the list has loaded or failed, so a quick submit keeps the remembered queue. */
  const chosen = async (): Promise<string | undefined> => {
    await loaded;
    return selected()?.id;
  };
  return { queues: list, selected, chosen, select, failure };
}

export type Queues = ReturnType<typeof createQueues>;