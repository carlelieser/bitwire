// The edit sheet (FEATURES §5 "Job editor"): name, folder, queue, category,
// and checksum of unfinished jobs, and the category of a finished one.

import { createSignal, Show } from "solid-js";

import { createFreeSpace } from "../add/space";
import { CategoryField } from "../category/CategoryField";
import { assignCategory } from "../category/match";
import { ChecksumField } from "../checksum/ChecksumField";
import { Button, Disclosure, FieldMessage, InlineAlert, Select, Sheet } from "../components";
import { isComposingKey } from "../components/composition";
import type { EngineApi, JobView } from "../engine/rpc.gen";
import type { SizeBase } from "../jobs/format";
import { AdvancedFields, ConnectionsField } from "../request/AdvancedFields";
import { createDefaultConnections } from "../request/defaults";
import { DownloadLimitField } from "../request/DownloadLimitField";
import { isOptionField, type RequestRefusals } from "../request/refusal";
import { createEditForm, type EditForm } from "./form";
import { fieldsFor, isMixed, remainingBytes, spaceWarning } from "./model";
import "./edit.css";

export interface EditSheetProps {
  api: EngineApi;
  jobs: readonly JobView[];
  /** Queue names by id, in the engine's order. */
  queues: ReadonlyMap<string, string>;
  sizeBase: SizeBase;
  chooseFolder: (current: string) => Promise<string | null>;
  /** The field focused on opening: Name, or Checksum for **Add checksum…**. */
  focus?: "name" | "checksum";
  onClose: () => void;
}

export function EditSheet(props: EditSheetProps) {
  const form = createEditForm(props.api, () => props.jobs, () => props.onClose());
  const fields = fieldsFor(props.jobs);
  const isChecksumFocused = props.focus === "checksum" && fields.includes("checksum");
  const fallback = createDefaultConnections(props.api);
  const title = props.jobs.length === 1 ? "Edit download" : `Edit ${props.jobs.length} downloads`;
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === "Enter" && !isComposingKey(event) && !(event.target instanceof HTMLButtonElement)) {
      event.preventDefault();
      void form.submit();
    }
  };
  return (
    <Sheet title={title} width={520} isOpen={true} onClose={() => props.onClose()} footer={<Footer form={form} onCancel={() => props.onClose()} />}>
      <div class="edit-form" onKeyDown={onKeyDown}>
        <Show when={form.refused()?.field === "sheet" ? form.refused() : undefined}>{(refused) => <InlineAlert severity="danger">{refused().text}</InlineAlert>}</Show>
        <Show when={fields.includes("name")}>
          <NameField form={form} isFocused={!isChecksumFocused} />
        </Show>
        <Show when={fields.includes("folder")}>
          <FolderField form={form} sheet={props} />
          <QueueField form={form} sheet={props} />
        </Show>
        <Show when={fields.includes("category")}>
          <CategoryOption form={form} job={props.jobs[0]} />
        </Show>
        <Show when={fields.includes("checksum")}>
          <LimitOption form={form} />
          <ConnectionsOption form={form} fallback={fallback()} />
          <ChecksumField value={form.value("checksum")} refusal={form.refused()?.field === "checksum" ? form.refused()?.text : undefined} onInput={(text) => form.set("checksum", text)} autofocus={isChecksumFocused} />
        </Show>
        <Show when={fields.includes("checksum")}>
          <AdvancedSection form={form} job={props.jobs[0]} />
        </Show>
      </div>
    </Sheet>
  );
}

function Footer(props: { form: EditForm; onCancel: () => void }) {
  return (
    <>
      <Button onClick={() => props.onCancel()}>Cancel</Button>
      <Button variant="primary" disabled={!props.form.canSave()} onClick={() => void props.form.submit()}>
        {props.form.isSaving() ? (props.form.isMoving() ? "Moving…" : "Saving…") : "Save"}
      </Button>
    </>
  );
}

function message(form: EditForm, field: "name" | "folder"): string | undefined {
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
    </div>
  );
}

function FolderField(props: { form: EditForm; sheet: EditSheetProps }) {
  const { form, sheet } = props;
  const text = () => message(form, "folder") ?? form.pickFailure();
  const question = () => (form.draft().folder === undefined || form.problems().folder !== undefined ? undefined : { directory: form.value("folder").trim() });
  const space = createFreeSpace(sheet.api, question, () => String(remainingBytes(sheet.jobs)));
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
      <Show when={warning()}>{(shown) => <InlineAlert severity="warning">{shown()}</InlineAlert>}</Show>
    </div>
  );
}

/** The job's category, which follows the job while the sheet is open until it is chosen here. */
function CategoryOption(props: { form: EditForm; job: JobView | undefined }) {
  const { form } = props;
  const lists = () => form.categories.settings()?.lists;
  /** What the rules pick: the category the engine reports while it is theirs, else the one this name and type give. */
  const automatic = () => {
    const found = lists();
    if (found === undefined || props.job === undefined) {
      return undefined;
    }
    return props.job.isCategoryChosen ? assignCategory(form.value("name"), props.job.mime, found) : props.job.category;
  };
  return (
    <CategoryField
      lists={lists()}
      failure={form.categories.failure()}
      value={form.value("category")}
      automatic={automatic()}
      refusal={form.refused()?.field === "category" ? form.refused()?.text : undefined}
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
    </div>
  );
}

/** The request options a refusal names, under their fields. */
function refusalsOf(form: EditForm): RequestRefusals {
  const refused = form.refused();
  if (refused === undefined || refused.field === "sheet" || !isOptionField(refused.field)) {
    return {};
  }
  return { [refused.field]: { text: refused.text, ...(refused.header === undefined ? {} : { header: refused.header }) } };
}

function fieldProps(form: EditForm) {
  return { draft: form.request.draft(), saved: form.request.saved(), refusals: refusalsOf(form), onChange: form.request.change, onEdit: () => undefined };
}

function LimitOption(props: { form: EditForm }) {
  return <DownloadLimitField {...fieldProps(props.form)} />;
}

function ConnectionsOption(props: { form: EditForm; fallback: number | undefined }) {
  return <ConnectionsField {...fieldProps(props.form)} fallback={props.fallback} />;
}

/** A refusal in an option opens the section, so its message is not hidden. */
function AdvancedSection(props: { form: EditForm; job: JobView | undefined }) {
  const [isOpen, setOpen] = createSignal(false);
  const { request } = props.form;
  const isRefused = () => Object.keys(refusalsOf(props.form)).some((field) => !IN_FIELDS.has(field));
  const isRunning = () => props.job !== undefined && RUNNING.has(props.job.state);
  return (
    <Disclosure title="Advanced" isOpen={isOpen() || isRefused()} onToggle={setOpen}>
      <Show when={request.failure()}>{(reason) => <InlineAlert severity="danger">{`Bitwire couldn't read this download's saved options: ${reason()}`}</InlineAlert>}</Show>
      <Show when={request.isLoaded()}>
        <Show when={isRunning()}>
          <InlineAlert severity="info">A running download keeps the options it started with; pause and resume it to use the new ones.</InlineAlert>
        </Show>
        <AdvancedFields {...fieldProps(props.form)} />
      </Show>
    </Disclosure>
  );
}

/** The fields the editor shows outside Advanced, so a refusal of them does not open it. */
const IN_FIELDS: ReadonlySet<string> = new Set(["maxConnections", "downloadLimit"]);

const RUNNING: ReadonlySet<string> = new Set(["starting", "resolving", "active"]);
