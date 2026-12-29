import { Show } from "solid-js";

import { Menu } from "../components";
import { BROWSER_SCHEDULER, type Scheduler } from "../engine/scheduler";
import { message } from "../i18n";
import type { QueueView } from "../engine/rpc.gen";
import { countOf } from "./counts";
import type { QueueControls } from "./queueControls";
import { QueueDeleteDialog } from "./QueueDeleteDialog";
import { type QueueAction, queueActions, queueMenuItems } from "./queueMenu";
import type { FolderPicker } from "../shell";
import { QueueSheet } from "./QueueSheet";
import type { SidebarState } from "./state";

export interface QueueDialogsProps {
  state: SidebarState;
  controls: QueueControls;
  chooseFolder: FolderPicker;
  scheduler?: Scheduler;
}

/** Gives focus back to the queue's item, or to **+** after a new queue, once a dialog has closed. */
function returnFocus(queueId: string | undefined, scheduler: Scheduler) {
  const selector = queueId === undefined ? ".sidebar .sidebar-add" : `.sidebar [data-queue-id="${CSS.escape(queueId)}"]`;
  scheduler.after(0, () => document.querySelector<HTMLElement>(selector)?.focus());
}

export function QueueDialogs(props: QueueDialogsProps) {
  const { controls, state } = props;
  const scheduler = props.scheduler ?? BROWSER_SCHEDULER;
  const closeSheet = (queueId: string | undefined) => {
    controls.setEditing(null);
    returnFocus(queueId, scheduler);
  };
  /** Focus goes to the default queue, which took the jobs, as the deleted queue's item is gone. */
  let deleted: string | undefined;
  const closeQuestion = (queueId: string) => {
    controls.setDeleting(null);
    returnFocus(deleted === queueId ? defaultQueue()?.id : queueId, scheduler);
  };
  const queues = () => state.queues() ?? [];
  const opened = () => controls.menu();
  const groups = () => {
    const menu = opened();
    return menu === null ? [] : queueMenuItems(queueActions(menu.queue, false));
  };
  const select = (id: string) => {
    const menu = opened();
    if (menu !== null) {
      // After the Enter that chose the item, or it would press the dialog's focused button.
      scheduler.after(0, () => controls.run(id as QueueAction, menu.queue));
    }
  };
  const count = (id: string) => {
    const counts = state.counts();
    return counts === null ? 0 : countOf(counts, { kind: "queue", id });
  };
  const defaultQueue = () => queues().find((queue) => queue.isDefault);
  const confirmDelete = async (queue: QueueView) => {
    const refusal = await controls.remove(queue);
    deleted = refusal === undefined ? queue.id : undefined;
    return refusal;
  };
  return (
    <>
      <Menu label={message("sidebar-queue-label", { name: opened()?.queue.name ?? "" })} anchor={opened()?.anchor ?? null} groups={groups()} onSelect={select} onClose={() => controls.setMenu(null)} />
      <Show when={controls.editing()}>
        {(editing) => <QueueSheet queue={editing().queue} queues={queues()} save={controls.save} chooseFolder={props.chooseFolder} onClose={() => closeSheet(editing().queue?.id)} />}
      </Show>
      <Show when={controls.deleting()}>
        {(queue) => <QueueDeleteDialog queue={queue()} count={count(queue().id)} defaultName={defaultQueue()?.name ?? message("sidebar-default-name")} onClose={() => closeQuestion(queue().id)} onConfirm={confirmDelete} />}
      </Show>
    </>
  );
}
