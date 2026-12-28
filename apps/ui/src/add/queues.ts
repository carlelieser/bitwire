import { createMemo, createSignal } from "solid-js";

import type { EngineApi, QueueView } from "../engine/rpc.gen";
import { reasonOf } from "../engine/errors";
import { type Words, message } from "../i18n";
import type { SortedFolders } from "./sorted";

export const QUEUE_KEY = "add-dialog-queue";

export function pickQueue(queues: readonly QueueView[], remembered: string | null, preset?: string): QueueView | undefined {
  const find = (id: string | null | undefined) => queues.find((queue) => queue.id === id);
  return find(preset) ?? find(remembered) ?? queues.find((queue) => queue.isDefault);
}

export function folderSource(folder: string, queue: QueueView | undefined, sorted?: SortedFolders): Words {
  if (folder.trim() !== "") {
    return "";
  }
  if (queue?.directory !== undefined) {
    return message("add-folder-from-queue", { queue: queue.name });
  }
  if (sorted === undefined) {
    return message("add-folder-default");
  }
  return sorted.names.length === 1 ? message("add-folder-from-category", { category: sorted.names[0] ?? "" }) : message("add-folder-from-each-category");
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