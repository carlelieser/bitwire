import { ConfirmDialog } from "../components";
import type { QueueView } from "../engine/rpc.gen";
import { deleteQuestion } from "./queueMenu";

export interface QueueDeleteDialogProps {
  queue: QueueView;
  /** The queue's jobs, which move to the default queue. */
  count: number;
  defaultName: string;
  onClose: () => void;
  onConfirm: (queue: QueueView) => void;
}

/** Asks before deleting a queue (FEATURES §5.1 "Confirmation dialogs"); reads the queue once, as confirming closes it. */
export function QueueDeleteDialog(props: QueueDeleteDialogProps) {
  const asked = props.queue;
  const question = deleteQuestion(asked, props.count, props.defaultName);
  return <ConfirmDialog title={question.title} body={question.body} keep={question.keep} confirm={question.confirm} onClose={props.onClose} onConfirm={() => props.onConfirm(asked)} />;
}
