// The add dialog (FEATURES §5 "Add dialog", F-1.1): paste or type inputs,
// see each one probed, then add them running or paused.

import { createSignal, For, Show } from "solid-js";

import { Button, FieldMessage, InlineAlert, Sheet, SplitButton } from "../components";
import type { EngineApi, JobView } from "../engine/rpc.gen";
import type { SizeBase } from "../jobs/format";
import { EntryList } from "./EntryList";
import { type AddForm, createAddForm, type FindJob } from "./form";
import "./add.css";

export interface AddDialogProps {
  api: EngineApi;
  /** Text to start with, such as a pasted URL. */
  initial: string;
  findJob: FindJob;
  sizeBase: SizeBase;
  isMac: boolean;
  onClose: () => void;
  onAdded: (jobs: JobView[]) => void;
}

export function AddDialog(props: AddDialogProps) {
  const form = createAddForm(props.api, props.initial, props.findJob);
  const add = async (isPaused: boolean) => {
    if (!form.canSubmit()) {
      return;
    }
    const jobs = await form.send(isPaused);
    if (jobs !== undefined) {
      props.onAdded(jobs);
    }
  };
  const onKeyDown = (event: KeyboardEvent) => {
    const isModified = props.isMac ? event.metaKey : event.ctrlKey;
    if (event.key === "Enter" && (isModified || !(event.target instanceof HTMLTextAreaElement))) {
      event.preventDefault();
      void add(isModified);
    }
  };
  const footer = <Footer canSubmit={form.canSubmit()} onCancel={() => props.onClose()} onAdd={(isPaused) => void add(isPaused)} />;
  return (
    <Sheet title="Add downloads" isOpen={true} onClose={() => props.onClose()} footer={footer}>
      <div class="add-form" onKeyDown={onKeyDown}>
        <Show when={form.failure()}>
          {(message) => (
            <InlineAlert severity="danger" action={{ label: "Retry", onClick: () => void add(false) }}>
              {message()}
            </InlineAlert>
          )}
        </Show>
        <InputField form={form} />
        <Rejected lines={form.rejected()} />
        <Show when={form.entries().length > 0}>
          <EntryList form={form} sizeBase={props.sizeBase} />
        </Show>
        <FolderField form={form} />
      </div>
    </Sheet>
  );
}

/** Enter downloads, ⌘/Ctrl+Enter adds paused, Esc cancels. */
function Footer(props: { canSubmit: boolean; onCancel: () => void; onAdd: (isPaused: boolean) => void }) {
  return (
    <>
      <Button onClick={() => props.onCancel()}>Cancel</Button>
      <SplitButton label="Download" disabled={!props.canSubmit} onClick={() => props.onAdd(false)} alternatives={[{ label: "Add paused", onSelect: () => props.onAdd(true) }]} />
    </>
  );
}

function InputField(props: { form: AddForm }) {
  return (
    <div class="bw-field">
      <label for="add-inputs">Links</label>
      <textarea
        id="add-inputs"
        class="bw-input add-inputs"
        rows={3}
        placeholder="One link per line"
        spellcheck={false}
        value={props.form.text()}
        onInput={(event) => props.form.edit(event.currentTarget.value)}
        autofocus
      />
    </div>
  );
}

/** Lines that aren't inputs are listed, never dropped silently (F-1.1). */
function Rejected(props: { lines: string[] }) {
  const [isShown, setShown] = createSignal(false);
  const count = () => props.lines.length;
  return (
    <Show when={count() > 0}>
      <InlineAlert severity="warning" action={isShown() ? undefined : { label: "Show lines", onClick: () => setShown(true) }}>
        {count() === 1 ? "1 line isn't a valid URL and was skipped." : `${count()} lines aren't valid URLs and were skipped.`}
        <Show when={isShown()}>
          <ul class="add-rejected">
            <For each={props.lines}>{(line) => <li>{line}</li>}</For>
          </ul>
        </Show>
      </InlineAlert>
    </Show>
  );
}

function FolderField(props: { form: AddForm }) {
  const isValid = () => props.form.isFolderValid();
  return (
    <div class="bw-field">
      <label for="add-folder">Folder</label>
      <input
        id="add-folder"
        class="bw-input"
        spellcheck={false}
        value={props.form.folder()}
        aria-invalid={!isValid()}
        aria-describedby="add-folder-message"
        onInput={(event) => props.form.setFolder(event.currentTarget.value)}
      />
      <FieldMessage id="add-folder-message" severity={isValid() ? "info" : "danger"} text={isValid() ? (props.form.folder().trim() === "" ? "Default folder" : "") : "Enter a full folder path."} />
    </div>
  );
}
