// The add dialog (FEATURES §5 "Add dialog", F-1.1): paste or type inputs,
// see each one probed, then add them running or paused.

import { type Accessor, createEffect, createMemo, createSignal, For, on, onMount, Show } from "solid-js";

import { useCategories } from "../categories/context";
import type { LiveCategories } from "../categories/list";
import { Button, FieldMessage, InlineAlert, Panel, Prose, Select, Sheet, SplitButton } from "../components";
import { isComposingKey } from "../components/composition";
import type { EngineApi, QueueView } from "../engine/rpc.gen";
import { message } from "../i18n";
import type { DuplicateTransport } from "./duplicates";
import type { SizeBase } from "../jobs/format";
import { useAvailablePlugins } from "../plugins/context";
import { createDefaultConnections } from "../request/defaults";
import { type AdvancedState, createAdvancedState } from "./advanced";
import { savedFolder } from "./destination";
import { type Destination, EntryAdvanced, EntryCategory, EntryChecksum, EntryDetail, EntryName } from "./EntryDetail";
import { EntryList } from "./EntryList";
import { createJobChanges, createNamePreview, type NameState } from "./namePreview";
import { MAX_PREVIEW_ROWS, previewQuestion } from "./nameClash";
import { type AddForm, createAddForm, type NothingToAdd, type PluginRows } from "./form";
import { isToAdd } from "./model";
import { addNotice } from "./notices";
import type { AddedJobs, Limits } from "./submit";
import { PerRow } from "./PerRow";
import { createAddPlugins } from "./pluginForms";
import { RowPluginSections, SharedPluginSections } from "./PluginSections";
import { type FolderContext, FolderField, keptSource, spaceQuestion } from "./AddFolder";
import { createQueues, type Queues } from "./queues";
import type { Arrival } from "./session";
import { createFreeSpace, shortage, shortageText } from "./space";
import { folderShare, sortedFolders } from "./sorted";
import { createTally } from "./tally";
import type { FolderPicker } from "../shell";
import { addsOnKey } from "./submitKey";
import "./add.css";

export interface AddDialogProps {
  api: EngineApi;
  /** The engine's events, after which the dialog asks again what the names become. */
  transport: DuplicateTransport;
  /** Text to start with, such as a pasted URL. */
  initial: string;
  /** The queue to start with, as when adding from a queue's empty view. */
  queue?: string | undefined;
  /** Text that came for the open dialog, such as a link dropped on it. */
  arrival?: (() => Arrival | undefined) | undefined;
  /** In a window of its own, not a sheet on the main window. */
  isStandalone?: boolean | undefined;
  sizeBase: SizeBase;
  isMac: boolean;
  onClose: () => void;
  /** The jobs made, by id and as the views read back, and what the add has to say of its rows. */
  onAdded: (added: AddedJobs, notice: string | undefined) => void;
  chooseFolder: FolderPicker;
  /** How much one call and one read carry: the engine's own, unless a test sets smaller. */
  limits?: Limits | undefined;
}

export function AddDialog(props: AddDialogProps) {
  const plugins = useAvailablePlugins();
  // The queue is read once the dialog is drawn, after the queues are made, which keeps the engine's calls in their order without plugins.
  const pluginsFor = plugins === undefined ? undefined : (rows: PluginRows) => createAddPlugins({ plugins, ...rows, queue: () => queues.selected()?.id });
  const form = createAddForm(props.api, props.initial, { pluginsFor, limits: props.limits, transport: props.transport });
  const queues = createQueues(props.api, localStorage, props.queue);
  const categories = useCategories();
  const checked = createMemo(() => form.tally.changes("toAdd"));
  const folderShares = createTally(form, (entry) => folderShare(entry, categories()));
  const folderContext = (): FolderContext => ({ queue: queues.selected(), categories: categories(), sorted: sortedFolders(folderShares, categories()) });
  const jobChanges = createJobChanges(props.transport);
  const names = createNamePreview(
    props.api,
    () => previewQuestion({ entries: form.first(isToAdd, MAX_PREVIEW_ROWS), folder: form.folder(), queue: queues.selected()?.id }, form.isFolderValid()),
    () => [categories(), jobChanges()],
  );
  createEffect(() => form.paths.follow(names(), form.row));
  const advanced = createAdvancedState(localStorage);
  const fallback = createDefaultConnections(props.api);
  const space = createFreeSpace(props.api, () => spaceQuestion(form, folderContext()), checked);
  createEffect(on(() => props.arrival?.(), (arrived) => arrived !== undefined && form.append(arrived.text), { defer: true }));
  const add = async (isPaused: boolean) => {
    if (!form.canSubmit()) {
      return;
    }
    const added = await form.send(isPaused, queues.chosen);
    if (added !== undefined) {
      props.onAdded({ ids: added.ids, jobs: added.jobs }, addNotice(added));
    }
  };
  const footer = <Footer canSubmit={form.canSubmit()} nothingToAdd={form.nothingToAdd()} onCancel={() => props.onClose()} onAdd={(isPaused) => void add(isPaused)} />;
  const body = <AddBody {...props} form={form} names={names} queues={queues} categories={categories} folderContext={folderContext} space={space} advanced={advanced} fallback={fallback} onAdd={(isPaused) => void add(isPaused)} />;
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
  names: Accessor<NameState>;
  queues: Queues;
  categories: Accessor<LiveCategories>;
  folderContext: Accessor<FolderContext>;
  space: ReturnType<typeof createFreeSpace>;
  advanced: AdvancedState;
  fallback: () => number | undefined;
  onAdd: (isPaused: boolean) => void;
}

/** Enter downloads, ⌘/Ctrl+Enter adds paused. */
function AddBody(props: AddBodyProps) {
  const { form, queues, categories } = props;
  // One row's Name and Checksum sit apart, as "Layout, one URL" puts them.
  const isAlone = () => form.count() === 1;
  const alone = () => (isAlone() ? form.selected() : undefined);
  const amongSeveral = () => (isAlone() ? undefined : form.selected());
  const destination: Destination = (entry) => savedFolder(entry, { folder: form.folder(), queue: queues.selected(), categories: categories() });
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
            <Prose text={message()} />
          </InlineAlert>
        )}
      </Show>
      <Show when={form.unknownOutcome()}>{(warning) => (
          <InlineAlert severity="warning">
            <Prose text={warning()} />
          </InlineAlert>
        )}</Show>
      <InputField form={form} />
      <Rejected lines={form.rejected()} />
      <Show when={form.count() > 0}>
        <EntryList form={form} sizeBase={props.sizeBase} names={props.names} />
      </Show>
      <DuplicateAlert isRefused={form.duplicates.isRefused()} />
      <PerRow entry={amongSeveral()}>
        {(entry) => <EntryDetail form={form} entry={entry()} destination={destination} names={props.names} categories={categories} state={props.advanced} fallback={props.fallback()} hasPlugins={form.plugins.rowSections(entry()).length > 0} plugins={<RowPluginSections plugins={form.plugins} entry={entry()} />} />}
      </PerRow>
      <Show when={alone()}>{(entry) => <EntryName form={form} entry={entry()} destination={destination} names={props.names} />}</Show>
      <FolderField form={form} context={props.folderContext} kept={() => keptSource(form, props.names(), categories())} onChoose={() => void form.chooseFolder(props.chooseFolder)} />
      <Show when={queues.failure()}>
        {(message) => <InlineAlert severity="warning">{`Bitwire couldn't load your queues: ${message()}`}</InlineAlert>}
      </Show>
      <Show when={queues.selected()}>{(queue) => <QueueField queues={queues} queue={queue()} onMoved={() => form.forgetOverwrites()} />}</Show>
      <Show when={alone()}>{(entry) => <EntryCategory form={form} entry={entry()} categories={categories} />}</Show>
      <Show when={alone()}>{(entry) => <EntryChecksum form={form} entry={entry()} />}</Show>
      <PerRow entry={alone()}>{(entry) => <RowPluginSections plugins={form.plugins} entry={entry()} />}</PerRow>
      <SharedPluginSections plugins={form.plugins} isSplit={form.isSplit} />
      <PerRow entry={alone()}>{(entry) => <EntryAdvanced form={form} entry={entry()} state={props.advanced} fallback={props.fallback()} />}</PerRow>
      <ShortageAlert {...props} />
    </div>
  );
}

/** What the dialog says when the engine refused the check for duplicates: a link that is already a download may be added again. */
export const DUPLICATE_CHECK_REFUSED = "Bitwire couldn't check these links against your downloads, so one you already have may be added again.";

function DuplicateAlert(props: { isRefused: boolean }) {
  return (
    <Show when={props.isRefused}>
      <InlineAlert severity="info">{DUPLICATE_CHECK_REFUSED}</InlineAlert>
    </Show>
  );
}

/** The warning for a volume with less room than the checked rows need. */
function ShortageAlert(props: AddBodyProps) {
  return (
    <Show when={shortage(props.form.tally, props.space())}>
      {(found) => (
        <InlineAlert severity="warning" action={{ label: "Change folder", onClick: () => void props.form.chooseFolder(props.chooseFolder) }}>
          {shortageText(found(), props.sizeBase)}
        </InlineAlert>
      )}
    </Show>
  );
}

/** What the line beside Download says, by why nothing is left to add (FEATURES §5 "Add dialog"). */
function nothingToAddText(reason: NothingToAdd): string {
  const texts: Record<NothingToAdd, string> = {
    skipped: message("add-nothing-to-add-skipped"),
    unchecked: message("add-nothing-to-add-unchecked"),
    empty: message("add-nothing-to-add-empty"),
    unavailable: message("add-nothing-to-add-unavailable"),
  };
  return texts[reason];
}
const NOTHING_TO_ADD_ID = "add-nothing-to-add";

/** Enter downloads, ⌘/Ctrl+Enter adds paused, Esc cancels. */
function Footer(props: { canSubmit: boolean; nothingToAdd: NothingToAdd | undefined; onCancel: () => void; onAdd: (isPaused: boolean) => void }) {
  return (
    <>
      <div class="add-footer-note" role="status">
        <Show when={props.nothingToAdd}>{(reason) => <FieldMessage id={NOTHING_TO_ADD_ID} severity="info" text={nothingToAddText(reason())} />}</Show>
      </div>
      <Button onClick={() => props.onCancel()}>Cancel</Button>
      <SplitButton
        label="Download"
        disabled={!props.canSubmit}
        describedBy={props.nothingToAdd === undefined ? undefined : NOTHING_TO_ADD_ID}
        onClick={() => props.onAdd(false)}
        alternatives={[{ label: "Add paused", onSelect: () => props.onAdd(true) }]}
      />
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

/** The queue new jobs land in; the engine's default when none is chosen (FEATURES §5). */
function QueueField(props: { queues: Queues; queue: QueueView; onMoved: () => void }) {
  return (
    <div class="bw-field">
      <label for="add-queue">Queue</label>
      <Select
        id="add-queue"
        label="Queue"
        value={props.queue.id}
        options={props.queues.queues().map((queue) => ({ value: queue.id, label: queue.name }))}
        onChange={(id) => {
          if (id !== props.queue.id) {
            props.onMoved();
          }
          props.queues.select(id);
        }}
      />
    </div>
  );
}
