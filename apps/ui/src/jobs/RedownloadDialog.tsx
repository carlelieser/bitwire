import { Show } from "solid-js";

import { ConfirmDialog } from "../components";
import type { SizeBase } from "./format";
import type { createRedownload } from "./hooks";
import { redownloadDialog } from "./redownload";
import type { JobView } from "../engine/rpc.gen";

export interface RedownloadDialogProps {
  redownload: ReturnType<typeof createRedownload>;
  sizeBase: SizeBase;
}

/** Asks before discarding what was downloaded (FEATURES §5.1 "Confirmation dialogs"). */
export function RedownloadDialog(props: RedownloadDialogProps) {
  return <Show when={props.redownload.jobs()}>{(jobs) => <Question jobs={jobs()} sizeBase={props.sizeBase} redownload={props.redownload} />}</Show>;
}

/** Reads the jobs once: confirming closes the dialog first, and the accessor is stale by then. */
function Question(props: { jobs: readonly JobView[]; sizeBase: SizeBase; redownload: RedownloadDialogProps["redownload"] }) {
  const asked = props.jobs;
  const dialog = () => redownloadDialog(asked, props.sizeBase);
  return (
    <ConfirmDialog
      title={dialog().title}
      body={dialog().body}
      keep={dialog().keep}
      confirm={dialog().confirm}
      onClose={props.redownload.close}
      onConfirm={() => props.redownload.confirm(asked)}
    />
  );
}
