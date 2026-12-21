import { Show } from "solid-js";

import { ConfirmDialog } from "../components";
import type { SizeBase } from "./format";
import type { createRemoval } from "./hooks";
import { type RemovalPlan, removalDialog } from "./removal";

export interface RemoveDialogProps {
  removal: ReturnType<typeof createRemoval>;
  sizeBase: SizeBase;
}

/** Asks whether to cancel or remove the planned jobs (FEATURES §5.1 "Confirmation dialogs"). */
export function RemoveDialog(props: RemoveDialogProps) {
  return <Show when={props.removal.plan()}>{(plan) => <Question plan={plan()} sizeBase={props.sizeBase} removal={props.removal} />}</Show>;
}

/** Reads the plan once: confirming closes the dialog first, and the plan's accessor is stale by then. */
function Question(props: { plan: RemovalPlan; sizeBase: SizeBase; removal: RemoveDialogProps["removal"] }) {
  const asked = props.plan;
  const dialog = () => removalDialog(asked, props.sizeBase);
  return (
    <ConfirmDialog
      title={dialog().title}
      body={dialog().body}
      keep={dialog().keep}
      confirm={dialog().confirm}
      checks={dialog().checks}
      onClose={props.removal.close}
      onConfirm={(checked) => props.removal.confirm(asked, checked)}
    />
  );
}
