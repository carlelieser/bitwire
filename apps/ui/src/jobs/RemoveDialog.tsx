import { Show } from "solid-js";

import { ConfirmDialog } from "../components";
import { message } from "../i18n";
import type { SizeBase } from "./format";
import type { createRemoval } from "./hooks";
import { type RemovalPlan, removalDialog } from "./removal";

export interface RemoveDialogProps {
  removal: ReturnType<typeof createRemoval>;
  sizeBase: SizeBase;
  /** Puts the focus on the list, where the removed rows were (P-142). */
  focusList: () => void;
}

/** Asks whether to cancel or remove the planned jobs (FEATURES §5.1 "Confirmation dialogs"). */
export function RemoveDialog(props: RemoveDialogProps) {
  return <Show when={props.removal.plan()}>{(plan) => <Question plan={plan()} sizeBase={props.sizeBase} removal={props.removal} focusList={props.focusList} />}</Show>;
}

/** Reads the plan once: the dialog stays open while the engine is asked, and the plan's accessor goes stale as the rows leave. */
function Question(props: { plan: RemovalPlan; sizeBase: SizeBase; removal: RemoveDialogProps["removal"]; focusList: () => void }) {
  const asked = props.plan;
  const dialog = () => removalDialog(asked, props.sizeBase);
  return (
    <ConfirmDialog
      title={dialog().title}
      body={dialog().body}
      keep={dialog().keep}
      confirm={dialog().confirm}
      busy={message(asked.finished.length === 0 ? "jobs-cancelling" : "jobs-removing")}
      checks={dialog().checks}
      isHeld={true}
      isFocusReturned={true}
      fallbackFocus={props.focusList}
      onClose={props.removal.close}
      onConfirm={(checked) => props.removal.confirm(asked, checked)}
    />
  );
}
