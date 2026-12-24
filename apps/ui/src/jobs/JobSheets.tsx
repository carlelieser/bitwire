// The sheets and dialogs the job view opens over the list: remove, re-download, edit, and add.

import { Show } from "solid-js";

import { AddDialog } from "../add/AddDialog";
import type { FindJob } from "../add/entries";
import type { createAddSession } from "../add/session";
import type { AddedJobs } from "../add/submit";
import type { EngineApi } from "../engine/rpc.gen";
import type { EngineTransport } from "../engine/transport";
import { EditSheet } from "../edit/EditSheet";
import type { Shell } from "../shell";
import type { SizeBase } from "./format";
import type { createDialogs } from "./hooks";
import { RedownloadDialog } from "./RedownloadDialog";
import { RemoveDialog } from "./RemoveDialog";

export interface JobSheetsProps {
  api: EngineApi;
  transport: Pick<EngineTransport, "listen">;
  shell: Pick<Shell, "chooseFolder">;
  dialogs: ReturnType<typeof createDialogs>;
  adder: ReturnType<typeof createAddSession>;
  queueNames: () => ReadonlyMap<string, string>;
  findJob: FindJob;
  onAdded: (added: AddedJobs, notice: string | undefined) => void;
  sizeBase: SizeBase;
  isMac: boolean;
}

export function JobSheets(props: JobSheetsProps) {
  const { removal, redownload, edit } = props.dialogs;
  const { adder } = props;
  return (
    <>
      <RemoveDialog removal={removal} sizeBase={props.sizeBase} />
      <RedownloadDialog redownload={redownload} sizeBase={props.sizeBase} />
      <Show when={edit.jobs()}>
        {(jobs) => <EditSheet api={props.api} jobs={jobs()} removed={edit.gone()} focus={edit.focus()} queues={props.queueNames()} sizeBase={props.sizeBase} chooseFolder={props.shell.chooseFolder} onClose={edit.close} />}
      </Show>
      <Show when={adder.initial() !== null}>
        <AddDialog api={props.api} transport={props.transport} findJob={props.findJob} initial={adder.initial() ?? ""} queue={adder.queue()} arrival={adder.arrival} sizeBase={props.sizeBase} isMac={props.isMac} onClose={adder.close} onAdded={props.onAdded} chooseFolder={props.shell.chooseFolder} />
      </Show>
    </>
  );
}
