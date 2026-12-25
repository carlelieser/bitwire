// The edit sheet (FEATURES §5 "Job editor"): name, folder, queue, category,
// and checksum of unfinished jobs, and the category of a finished one.

import { createSignal, Show } from "solid-js";

import { createFreeSpace } from "../add/space";
import { CategoryField } from "../category/CategoryField";
import { assignCategory } from "../category/match";
import { ChecksumField } from "../checksum/ChecksumField";
import { Button, Disclosure, FieldMessage, InlineAlert, Prose, Select, Sheet } from "../components";
import { isComposingKey } from "../components/composition";
import type { EngineApi, JobView } from "../engine/rpc.gen";
import { plain, type Words } from "../i18n";
import type { SizeBase } from "../jobs/format";
import { AdvancedFields, ConnectionsField, movedHint } from "../request/AdvancedFields";
import { createDefaultConnections } from "../request/defaults";
import { DownloadLimitField } from "../request/DownloadLimitField";
import { isOptionField, type RequestRefusals } from "../request/refusal";
import { revealOnChange } from "../request/reveal";
import { createEditForm, type EditForm } from "./form";
import type { FolderPicker } from "../shell";
import { fieldsFor, isMixed, remainingBytes, spaceWarning } from "./model";
import "./edit.css";

export interface EditSheetProps {
  api: EngineApi;
  jobs: readonly JobView[];
  /** The ids of those jobs the list no longer has, which were last seen as `jobs` shows them. */
  removed?: readonly string[];
  /** Queue names by id, in the engine's order. */
  queues: ReadonlyMap<string, string>;
  sizeBase: SizeBase;
  chooseFolder: FolderPicker;
  /** The field focused on opening: Name, or Checksum for **Add checksum…**. */
  focus?: "name" | "checksum";
  onClose: () => void;
}

export function EditSheet(props: EditSheetProps) {
  const form = createEditForm(props.api, () => props.jobs, () => props.onClose());
  const opened = fieldsFor(props.jobs);
  const fields = () => fieldsFor(props.jobs);
  const isFinishedWhileOpen = () => opened.includes("name") && !fields().includes("name");
  const isChecksumFocused = props.focus === "checksum" && opened.includes("checksum");
  const fallback = createDefaultConnections(props.api);
  const isRemoved = () => (props.removed ?? []).length > 0;
  const canSave = () => form.canSave() && !isRemoved();
  const title = props.jobs.length === 1 ? "Edit download" : `Edit ${props.jobs.length} downloads`;
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === "Enter" && !isComposingKey(event) && !(event.target instanceof HTMLButtonElement)) {
      event.preventDefault();
      if (canSave()) {
        void form.submit();
      }
    }
  };
  /** A finished job's only field is a button that Enter opens; once there is a change to save, Enter saves instead. */
  const onlyFieldKeyDown = (event: KeyboardEvent) => {
    const isOnlyField = fields().length === 1 && event.target instanceof HTMLButtonElement && event.target.classList.contains("bw-select");
    if (event.key === "Enter" && !isComposingKey(event) && isOnlyField && canSave()) {
      event.preventDefault();
      event.stopPropagation();
      void form.submit();
    }
  };
  return (
    <Sheet title={title} width={520} isOpen={true} onClose={() => props.onClose()} footer={<Footer form={form} canSave={canSave()} onCancel={() => props.onClose()} />}>
      <div class="edit-form" onKeyDown={onKeyDown} on:keydown={{ handleEvent: onlyFieldKeyDown, capture: true }}>
        <Show when={isFinishedWhileOpen()}>
          <InlineAlert severity="info">{FINISHED_TEXT}</InlineAlert>
        </Show>
        <Show when={isRemoved()}>
          <InlineAlert severity="warning">{removedText(props.removed?.length ?? 0, props.jobs.length)}</InlineAlert>
        </Show>
        <Show when={form.refused()?.field === "sheet" ? form.refused() : undefined}>{(refused) => <InlineAlert severity="danger"><Prose text={refused().text} /></InlineAlert>}</Show>
        <Show when={fields().includes("name")}>
          <NameField form={form} isFocused={!isChecksumFocused} />
        </Show>
        <Show when={fields().includes("folder")}>
          <FolderField form={form} sheet={props} />
          <QueueField form={form} sheet={props} />
        </Show>
        <Show when={fields().includes("category")}>
          <CategoryOption form={form} job={props.jobs[0]} />
        </Show>
        <Show when={fields().includes("checksum")}>
          <LimitOption form={form} />
          <ConnectionsOption form={form} fallback={fallback()} />
          <ChecksumField value={form.value("checksum")} hint={movedText(form.moved("checksum"))} refusal={form.refused()?.field === "checksum" ? plain(form.refused()?.text ?? "") : undefined} onInput={(text) => form.set("checksum", text)} autofocus={isChecksumFocused} />
        </Show>
        <Show when={fields().includes("checksum")}>
          <AdvancedSection form={form} job={props.jobs[0]} />
        </Show>
      </div>
    </Sheet>
  );
}

const FINISHED_TEXT = "This download finished; only its category can change.";

function removedText(removed: number, total: number): string {
  if (total === 1) {
    return "This download was removed, so there is nothing to save.";
  }
  return `${removed === 1 ? "1 of these downloads was" : `${removed} of these downloads were`} removed. Close this sheet and edit the rest again.`;
}

function Footer(props: { form: EditForm; canSave: boolean; onCancel: () => void }) {
  return (
    <>
      <Button onClick={() => props.onCancel()}>Cancel</Button>
      <Button variant="primary" disabled={!props.canSave} onClick={() => void props.form.submit()}>
        {props.form.isSaving() ? (props.form.isMoving() ? "Moving…" : "Saving…") : "Save"}
      </Button>
    </>
  );
}

function message(form: EditForm, field: "name" | "folder"): Words | undefined {
  const refused = form.refused();
  return form.problems()[field] ?? (refused?.field === field ? refused.text : undefined);
}

function NameField(props: { form: EditForm; isFocused: boolean }) {
  const text = () => message(props.form, "name");
  return (
    <div class="bw-field">
      <label for="edit-name">Name</label>
      <input id="edit-name" class="bw-input" spellcheck={false} value={props.form.value("name")} aria-invalid={text() !== undefined} aria-describedby="edit-name-message" onInput={(event) => props.form.set("name", event.currentTarget.value)} autofocus={props.isFocused} />
      <Show when={text()}>{(shown) => <FieldMessage id="edit-name-message" severity="danger" text={shown()} />}</Show>
      <Show when={props.form.moved("name")}>{(now) => <FieldMessage id="edit-name-moved" severity="info" text={movedHint(now())} />}</Show>
    </div>
  );
}

function FolderField(props: { form: EditForm; sheet: EditSheetProps }) {
  const { form, sheet } = props;
  const text = () => message(form, "folder") ?? form.pickFailure();
  const question = () => (form.draft().folder === undefined || form.problems().folder !== undefined ? undefined : { directory: form.value("folder").trim() });
  const space = createFreeSpace(sheet.api, question);
  const warning = () => {
    const state = space();
    return question() === undefined || state.kind !== "known" ? undefined : spaceWarning(state.space, { bytes: remainingBytes(sheet.jobs), count: sheet.jobs.length }, sheet.sizeBase);
  };
  return (
    <div class="bw-field">
      <label for="edit-folder">Folder</label>
      <div class="edit-folder">
        <input id="edit-folder" class="bw-input" spellcheck={false} placeholder={form.placeholder("folder")} value={form.value("folder")} aria-invalid={text() !== undefined} aria-describedby="edit-folder-message" onInput={(event) => form.set("folder", event.currentTarget.value)} />
        <Button onClick={() => void form.chooseFolder(sheet.chooseFolder)}>Choose…</Button>
      </div>
      <Show when={text()}>{(shown) => <FieldMessage id="edit-folder-message" severity="danger" text={shown()} />}</Show>
      <Show when={form.moved("folder")}>{(now) => <FieldMessage id="edit-folder-moved" severity="info" text={movedHint(now())} />}</Show>
      <Show when={warning()}>{(shown) => <InlineAlert severity="warning">{shown()}</InlineAlert>}</Show>
    </div>
  );
}

/** The job's category, which follows the job while the sheet is open until it is chosen here. */
function CategoryOption(props: { form: EditForm; job: JobView | undefined }) {
  const { form } = props;
  const items = () => (form.categories().isLoaded ? form.categories().items : undefined);
  /** The name the rules go by: the one typed while the sheet still has a Name field, else the job's. */
  const name = () => (props.job !== undefined && fieldsFor([props.job]).includes("name") ? form.value("name") : (props.job?.name ?? ""));
  /** What the rules pick: the category the engine reports while it is theirs and the name is as the job has it, else the one the name typed and the type give (a rename sorts it again). */
  const automatic = () => {
    const found = items();
    if (found === undefined || props.job === undefined) {
      return undefined;
    }
    const isSorting = props.job.isCategoryChosen || name() !== props.job.name;
    return isSorting ? assignCategory(name(), props.job.mime, found) : props.job.category;
  };
  return (
    <CategoryField
      items={items()}
      failure={form.categories().failure}
      value={form.value("category")}
      automatic={automatic()}
      refusal={form.refused()?.field === "category" ? plain(form.refused()?.text ?? "") : undefined}
      onChange={(category) => form.set("category", category)}
    />
  );
}

/** The select cannot hold an empty value, so "Mixed" is a value of its own that no queue id can be. */
const MIXED = "mixed";

function QueueField(props: { form: EditForm; sheet: EditSheetProps }) {
  const { sheet, form } = props;
  const isMixedStart = () => isMixed(sheet.jobs, "queue") && form.draft().queue === undefined;
  const options = () => [
    ...(isMixedStart() ? [{ value: MIXED, label: "Mixed" }] : []),
    ...[...sheet.queues].map(([value, label]) => ({ value, label })),
  ];
  return (
    <div class="bw-field">
      <label for="edit-queue">Queue</label>
      <Select id="edit-queue" label="Queue" value={isMixedStart() ? MIXED : form.value("queue")} options={options()} onChange={(id) => id !== MIXED && form.set("queue", id)} />
      <Show when={form.moved("queue")}>{(now) => <FieldMessage id="edit-queue-moved" severity="info" text={movedHint(sheet.queues.get(now()) ?? now())} />}</Show>
    </div>
  );
}

/** The request options a refusal names, under their fields. */
function refusalsOf(form: EditForm): RequestRefusals {
  const refused = form.refused();
  if (refused === undefined || refused.field === "sheet" || !isOptionField(refused.field)) {
    return {};
  }
  return { [refused.field]: { text: plain(refused.text), ...(refused.header === undefined ? {} : { header: refused.header }), ...(refused.signIn === undefined ? {} : { signIn: refused.signIn }) } };
}

function fieldProps(form: EditForm, input?: string) {
  const movedTo = { connections: form.request.moved("connections"), downloadLimit: form.request.moved("downloadLimit") };
  return { draft: form.request.draft(), input, saved: form.request.saved(), refusals: refusalsOf(form), movedTo, linkMovedTo: form.request.linkMovedTo(), onChange: form.request.change, onEdit: () => undefined };
}

function movedText(value: string | undefined): string | undefined {
  return value === undefined ? undefined : movedHint(value);
}

function LimitOption(props: { form: EditForm }) {
  return <DownloadLimitField {...fieldProps(props.form)} />;
}

function ConnectionsOption(props: { form: EditForm; fallback: number | undefined }) {
  return <ConnectionsField {...fieldProps(props.form)} fallback={props.fallback} />;
}

/** A refusal in an option opens the section, which then stays open until the person closes it. */
function AdvancedSection(props: { form: EditForm; job: JobView | undefined }) {
  const [isOpen, setOpen] = createSignal(false);
  const { request } = props.form;
  const refused = () => Object.keys(refusalsOf(props.form)).filter((field) => !IN_FIELDS.has(field));
  revealOnChange(() => refused().join(), () => setOpen(true));
  const isRunning = () => props.job !== undefined && RUNNING.has(props.job.state);
  return (
    <Disclosure title="Advanced" isOpen={isOpen()} onToggle={setOpen}>
      <Show when={request.failure()}>{(reason) => <InlineAlert severity="danger">{`Bitwire couldn't read this download's saved options: ${reason()}`}</InlineAlert>}</Show>
      <Show when={request.isLoaded()}>
        <Show when={isRunning()}>
          <InlineAlert severity="info">A running download keeps the options it started with; pause and resume it to use the new ones.</InlineAlert>
        </Show>
        <AdvancedFields {...fieldProps(props.form, props.job?.input)} />
      </Show>
    </Disclosure>
  );
}

/** The fields the editor shows outside Advanced, so a refusal of them does not open it. */
const IN_FIELDS: ReadonlySet<string> = new Set(["maxConnections", "downloadLimit"]);

const RUNNING: ReadonlySet<string> = new Set(["starting", "resolving", "active"]);
