import { ConfirmDialog } from "../components";
import type { Problem } from "../engine/errors";
import type { QueueView } from "../engine/rpc.gen";
import { message, sentence } from "../i18n";
import { deleteQuestion } from "./queueMenu";

export interface QueueDeleteDialogProps {
  queue: QueueView;
  /** The queue's jobs, which move to the default queue. */
  count: number;
  defaultName: string;
  onClose: () => void;
  /** Why the engine refused, or `undefined` when it deleted the queue. */
  onConfirm: (queue: QueueView) => Promise<Problem | undefined>;
}

/** Asks before deleting a queue (FEATURES §5.1 "Confirmation dialogs"), and stays open while the engine is asked; reads the queue once, as it goes from the list. */
export function QueueDeleteDialog(props: QueueDeleteDialogProps) {
  const asked = props.queue;
  const question = deleteQuestion(asked, props.count, props.defaultName);
  return (
    <ConfirmDialog
      title={question.title}
      body={question.body}
      keep={question.keep}
      confirm={question.confirm}
      busy={message("jobs-deleting-queue")}
      unknownText={sentence("sidebar-queue-delete-unknown", { name: asked.name })}
      isHeld={true}
      onClose={props.onClose}
      onConfirm={() => props.onConfirm(asked)}
    />
  );
}
