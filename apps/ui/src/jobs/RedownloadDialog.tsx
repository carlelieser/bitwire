import { Show } from "solid-js";

import { ConfirmDialog } from "../components";
import { message } from "../i18n";
import type { SizeBase } from "./format";
import type { createRedownload } from "./hooks";
import { redownloadDialog } from "./redownload";
import type { JobView } from "../engine/rpc.gen";

export interface RedownloadDialogProps {
  redownload: ReturnType<typeof createRedownload>;
  sizeBase: SizeBase;
  /** Puts the focus on the list, for when what had it is gone (P-142). */
  focusList: () => void;
}

/** Asks before discarding what was downloaded (FEATURES §5.1 "Confirmation dialogs"). */
export function RedownloadDialog(props: RedownloadDialogProps) {
  return <Show when={props.redownload.jobs()}>{(jobs) => <Question jobs={jobs()} sizeBase={props.sizeBase} redownload={props.redownload} focusList={props.focusList} />}</Show>;
}

/** Reads the jobs once: the dialog stays open while the engine is asked, and the accessor can go stale meanwhile. */
function Question(props: { jobs: readonly JobView[]; sizeBase: SizeBase; redownload: RedownloadDialogProps["redownload"]; focusList: () => void }) {
  const asked = props.jobs;
  const dialog = () => redownloadDialog(asked, props.sizeBase);
  return (
    <ConfirmDialog
      title={dialog().title}
      body={dialog().body}
      keep={dialog().keep}
      confirm={dialog().confirm}
      busy={message("jobs-redownloading")}
      isHeld={true}
      isFocusReturned={true}
      fallbackFocus={props.focusList}
      onClose={props.redownload.close}
      onConfirm={() => props.redownload.confirm(asked)}
    />
  );
}
