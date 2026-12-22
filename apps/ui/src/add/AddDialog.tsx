// The add dialog (FEATURES §5 "Add dialog", F-1.1): paste or type inputs,
// see each one probed, then add them running or paused.

import { createEffect, createSignal, For, on, onMount, Show } from "solid-js";

import { Button, FieldMessage, InlineAlert, Panel, Select, Sheet, SplitButton } from "../components";
import { isComposingKey } from "../components/composition";
import type { EngineApi, FsFreeSpaceParams, JobView, QueueView } from "../engine/rpc.gen";
import type { SizeBase } from "../jobs/format";
import { createDefaultConnections } from "../request/defaults";
import { type AdvancedState, createAdvancedState } from "./advanced";
import { EntryAdvanced, EntryChecksum, EntryDetail, EntryName } from "./EntryDetail";
import { EntryList } from "./EntryList";
import type { FindJob } from "./entries";
import { type AddForm, createAddForm } from "./form";
import { displayName, toAdd } from "./model";
import { createQueues, folderSource, type Queues } from "./queues";
import type { Arrival } from "./session";
import { createFreeSpace, shortage, shortageText } from "./space";
import { addsOnKey } from "./submitKey";
import "./add.css";

export interface AddDialogProps {
  api: EngineApi;
  /** Text to start with, such as a pasted URL. */
  initial: string;
  /** The queue to start with, as when adding from a queue's empty view. */
  queue?: string | undefined;
  /** Text that came for the open dialog, such as a link dropped on it. */
  arrival?: (() => Arrival | undefined) | undefined;
  /** In a window of its own, not a sheet on the main window. */
  isStandalone?: boolean | undefined;
  findJob: FindJob;
  sizeBase: SizeBase;
  isMac: boolean;
  onClose: () => void;
  /** The jobs made, and the names of rows whose options no job took. */
  onAdded: (jobs: JobView[], notApplied: string[]) => void;
  chooseFolder: (current: string) => Promise<string | null>;
}

export function AddDialog(props: AddDialogProps) {
  const form = createAddForm(props.api, props.initial, props.findJob);
  const queues = createQueues(props.api, localStorage, props.queue);
  const checked = () => toAdd(form.entries()).map((entry) => entry.input).join("\n");
  const advanced = createAdvancedState(localStorage);
  const fallback = createDefaultConnections(props.api);
  const space = createFreeSpace(props.api, () => spaceQuestion(form, queues.selected()), checked);
  createEffect(on(() => props.arrival?.(), (arrived) => arrived !== undefined && form.append(arrived.text), { defer: true }));
  const add = async (isPaused: boolean) => {
    if (!form.canSubmit()) {
      return;
    }
    const added = await form.send(isPaused, queues.chosen);
    if (added !== undefined) {
      props.onAdded(added.jobs, added.notApplied.map(displayName));
    }
  };
  const footer = <Footer canSubmit={form.canSubmit()} onCancel={() => props.onClose()} onAdd={(isPaused) => void add(isPaused)} />;
  const body = <AddBody {...props} form={form} queues={queues} space={space} advanced={advanced} fallback={fallback} onAdd={(isPaused) => void add(isPaused)} />;
  return (
    <Show
      when={props.isStandalone === true}
      fallback={
        <Sheet title="Add downloads" isOpen={true} onClose={() => props.onClose()} footer={footer}>
          {body}
        </Sheet>
      }
    >
      <Panel title="Add downloads" onClose={() => props.onClose()} footer={footer}>
        {body}
      </Panel>
    </Show>
  );
}

interface AddBodyProps extends AddDialogProps {
  form: AddForm;
  queues: Queues;
  space: ReturnType<typeof createFreeSpace>;
  advanced: AdvancedState;
  fallback: () => number | undefined;
  onAdd: (isPaused: boolean) => void;
}

/** Enter downloads, ⌘/Ctrl+Enter adds paused. */
function AddBody(props: AddBodyProps) {
  const { form, queues } = props;
  // One row's Name and Checksum sit apart, as "Layout, one URL" puts them.
  const isAlone = () => form.entries().length === 1;
  const alone = () => (isAlone() ? form.selected() : undefined);
  const amongSeveral = () => (isAlone() ? undefined : form.selected());
  const onKeyDown = (event: KeyboardEvent) => {
    const isModified = props.isMac ? event.metaKey : event.ctrlKey;
    if (!isComposingKey(event) && addsOnKey({ key: event.key, isModified, target: event.target as Element })) {
      event.preventDefault();
      props.onAdd(isModified);
    }
  };
  return (
    <div class="add-form" onKeyDown={onKeyDown}>
      <Show when={form.failure()}>
        {(message) => (
          <InlineAlert severity="danger" action={{ label: "Retry", onClick: () => props.onAdd(false) }}>
            {message()}
          </InlineAlert>
        )}
      </Show>
      <InputField form={form} />
      <Rejected lines={form.rejected()} />
      <Show when={form.entries().length > 0}>
        <EntryList form={form} sizeBase={props.sizeBase} />
      </Show>
      <Show when={amongSeveral()}>{(entry) => <EntryDetail form={form} entry={entry()} state={props.advanced} fallback={props.fallback()} />}</Show>
      <Show when={alone()}>{(entry) => <EntryName form={form} entry={entry()} />}</Show>
      <FolderField form={form} queue={queues.selected()} onChoose={() => void form.chooseFolder(props.chooseFolder)} />
      <Show when={queues.failure()}>
        {(message) => <InlineAlert severity="warning">{`Bitwire couldn't load your queues: ${message()}`}</InlineAlert>}
      </Show>
      <Show when={queues.selected()}>{(queue) => <QueueField queues={queues} queue={queue()} />}</Show>
      <Show when={alone()}>{(entry) => <EntryChecksum form={form} entry={entry()} />}</Show>
      <Show when={alone()}>{(entry) => <EntryAdvanced form={form} entry={entry()} state={props.advanced} fallback={props.fallback()} />}</Show>
      <ShortageAlert {...props} />
    </div>
  );
}

/** The warning for a volume with less room than the checked rows need. */
function ShortageAlert(props: AddBodyProps) {
  return (
    <Show when={shortage(props.form.entries(), props.space())}>
      {(found) => (
        <InlineAlert severity="warning" action={{ label: "Change folder", onClick: () => void props.form.chooseFolder(props.chooseFolder) }}>
          {shortageText(found(), props.sizeBase)}
        </InlineAlert>
      )}
    </Show>
  );
}

/** The folder the engine should measure; none while the typed folder is not a full path. */
function spaceQuestion(form: AddForm, queue: QueueView | undefined): FsFreeSpaceParams | undefined {
  if (!form.isFolderValid()) {
    return undefined;
  }
  const directory = form.folder().trim();
  return { ...(directory === "" ? {} : { directory }), ...(queue === undefined ? {} : { queue: queue.id }) };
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
  let field: HTMLTextAreaElement | undefined;
  onMount(() => field?.focus());
  return (
    <div class="bw-field">
      <label for="add-inputs">Links</label>
      <textarea
        id="add-inputs"
        ref={field}
        class="bw-input add-inputs"
        rows={3}
        placeholder="One link per line"
        spellcheck={false}
        value={props.form.text()}
        onInput={(event) => props.form.edit(event.currentTarget.value)}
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

/** What the folder field says: an invalid path first, then a picker failure, then the source of the folder. */
function folderMessage(form: AddForm, queue: QueueView | undefined): { severity: "info" | "danger"; text: string } {
  const failure = form.folderFailure();
  if (!form.isFolderValid()) {
    return { severity: "danger", text: "Enter a full folder path." };
  }
  if (failure !== undefined) {
    return { severity: "danger", text: failure };
  }
  return { severity: "info", text: folderSource(form.folder(), queue) };
}

function FolderField(props: { form: AddForm; queue: QueueView | undefined; onChoose: () => void }) {
  const isValid = () => props.form.isFolderValid();
  const message = () => folderMessage(props.form, props.queue);
  return (
    <div class="bw-field">
      <label for="add-folder">Folder</label>
      <div class="add-folder">
        <input
          id="add-folder"
          class="bw-input"
          spellcheck={false}
          value={props.form.folder()}
          aria-invalid={!isValid()}
          aria-describedby="add-folder-message"
          onInput={(event) => props.form.setFolder(event.currentTarget.value)}
        />
        <Button onClick={() => props.onChoose()}>Choose…</Button>
      </div>
      <FieldMessage id="add-folder-message" severity={message().severity} text={message().text} />
    </div>
  );
}

/** The queue new jobs land in; the engine's default when none is chosen (FEATURES §5). */
function QueueField(props: { queues: Queues; queue: QueueView }) {
  return (
    <div class="bw-field">
      <label for="add-queue">Queue</label>
      <Select
        id="add-queue"
        label="Queue"
        value={props.queue.id}
        options={props.queues.queues().map((queue) => ({ value: queue.id, label: queue.name }))}
        onChange={(id) => props.queues.select(id)}
      />
    </div>
  );
}
