import { createMemo, createSignal, Show } from "solid-js";

import { Button, FieldMessage, InlineAlert, Sheet, Stepper } from "../components";
import { message } from "../i18n";
import { isComposingKey } from "../components/composition";
import type { QueueView } from "../engine/rpc.gen";
import { plain, type Words } from "../i18n";
import { RateField } from "../limits/RateField";
import { createFolderPick } from "../folderPick";
import { isSameRate, type RateDraft } from "../limits/rateDraft";
import type { FolderPicker } from "../shell";
import { canSave, CONCURRENCY, concurrencyValue, type DraftProblems, draftOf, draftProblems, type QueueDraft, saveFailure, saveRefusal } from "./queueForm";

export interface QueueSheetProps {
  /** Absent for a new queue. */
  queue?: QueueView;
  /** Every queue, to keep names apart. */
  queues: readonly QueueView[];
  save: (queue: QueueView | undefined, draft: QueueDraft) => Promise<QueueView>;
  chooseFolder: FolderPicker;
  onClose: () => void;
}

function createSheetState(props: QueueSheetProps) {
  const initial = draftOf(props.queue);
  const [draft, setDraft] = createSignal<QueueDraft>(initial);
  const [failure, setFailure] = createSignal<Words>();
  /** The engine's reason for refusing the limit, until the limit changes. */
  const [limitRefusal, setLimitRefusal] = createSignal<string>();
  /** The engine's words for refusing the folder, until the folder changes. */
  const [folderRefusal, setFolderRefusal] = createSignal<Words>();
  const [isSaving, setSaving] = createSignal(false);
  const others = () => props.queues.filter((queue) => queue.id !== props.queue?.id);
  const problems = createMemo(() => draftProblems(draft(), others()));
  const pick = createFolderPick("sidebar-folder-not-unicode");
  const edit = (change: Partial<QueueDraft>) => {
    if ("limit" in change) {
      setLimitRefusal(undefined);
    }
    if ("folder" in change) {
      setFolderRefusal(undefined);
      pick.clear();
    }
    setDraft({ ...draft(), ...change });
  };
  const chooseFolder = () => pick.choose(props.chooseFolder, draft().folder, (folder) => edit({ folder }));
  /** A field's problem shows once its value differs from where it started. */
  const shown = <Field extends keyof QueueDraft>(field: Field): DraftProblems[Field] => (draft()[field] === initial[field] ? undefined : problems()[field]);
  const submit = async () => {
    if (!canSave(problems()) || isSaving()) {
      return;
    }
    setSaving(true);
    try {
      await props.save(props.queue, draft());
      props.onClose();
    } catch (error: unknown) {
      const refusal = saveRefusal(error);
      const place = { limit: (text: Words) => setLimitRefusal(plain(text)), folder: setFolderRefusal, sheet: setFailure }[refusal.field];
      place(refusal.text);
    } finally {
      setSaving(false);
    }
  };
  return { draft, edit, chooseFolder, pickProblem: pick.problem, problems, shown, failure, limitRefusal, folderRefusal, isSaving, submit };
}

type SheetState = ReturnType<typeof createSheetState>;

export function QueueSheet(props: QueueSheetProps) {
  const state = createSheetState(props);
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === "Enter" && event.target instanceof HTMLInputElement && !isComposingKey(event)) {
      event.preventDefault();
      void state.submit();
    }
  };
  const footer = (
    <>
      <Button onClick={() => props.onClose()}>{message("sidebar-cancel")}</Button>
      <Button variant="primary" disabled={!canSave(state.problems()) || state.isSaving()} onClick={() => void state.submit()}>
        {message("sidebar-save")}
      </Button>
    </>
  );
  return (
    <Sheet title={props.queue === undefined ? message("sidebar-new-queue-title") : message("sidebar-edit-queue-title")} isOpen={true} onClose={() => props.onClose()} footer={footer}>
      <div class="queue-form" onKeyDown={onKeyDown}>
        <Show when={state.failure()}>{(message) => <InlineAlert severity="danger">{saveFailure(plain(message()))}</InlineAlert>}</Show>
        <NameField state={state} />
        <ConcurrencyField state={state} fallback={props.queue?.maxActive} />
        <FolderField state={state} onChoose={() => void state.chooseFolder()} />
        <LimitField state={state} />
      </div>
    </Sheet>
  );
}

function NameField(props: { state: SheetState }) {
  const problem = () => props.state.shown("name");
  return (
    <div class="bw-field">
      <label for="queue-name">{message("sidebar-name-label")}</label>
      <input id="queue-name" class="bw-input" spellcheck={false} value={props.state.draft().name} aria-invalid={problem() !== undefined} aria-describedby={problem() === undefined ? undefined : "queue-name-message"} onInput={(event) => props.state.edit({ name: event.currentTarget.value })} autofocus />
      <Show when={problem()}>{(text) => <FieldMessage id="queue-name-message" severity="danger" text={text()} />}</Show>
    </div>
  );
}

function ConcurrencyField(props: { state: SheetState; fallback: number | undefined }) {
  const problem = () => props.state.shown("concurrency");
  const text = () => props.state.draft().concurrency;
  return (
    <div class="bw-field">
      <label for="queue-concurrency">{message("sidebar-concurrency-label")}</label>
      <Stepper
        label={message("sidebar-concurrency-label")}
        text={text()}
        value={concurrencyValue(text(), props.fallback ?? CONCURRENCY.min)}
        min={CONCURRENCY.min}
        max={CONCURRENCY.max}
        isInvalid={problem() !== undefined}
        describedBy={problem() === undefined ? undefined : "queue-concurrency-message"}
        onInput={(concurrency) => props.state.edit({ concurrency })}
        onCommit={(concurrency) => props.state.edit({ concurrency })}
      />
      <Show when={problem()}>{(message) => <FieldMessage id="queue-concurrency-message" severity="danger" text={message()} />}</Show>
    </div>
  );
}

function folderMessage(folder: string, refusal: Words | undefined, problems: DraftProblems, pickProblem: string | undefined): { severity: "info" | "danger"; text: Words } {
  const problem = refusal ?? problems.folder ?? pickProblem;
  if (problem !== undefined) {
    return { severity: "danger", text: problem };
  }
  return { severity: "info", text: folder.trim() === "" ? message("sidebar-folder-default") : message("sidebar-folder-new-downloads") };
}

function FolderField(props: { state: SheetState; onChoose: () => void }) {
  const fieldMessage = () => folderMessage(props.state.draft().folder, props.state.folderRefusal(), props.state.problems(), props.state.pickProblem());
  return (
    <div class="bw-field">
      <label for="queue-folder">{message("sidebar-folder-label")}</label>
      <div class="queue-folder">
        <input id="queue-folder" class="bw-input" spellcheck={false} placeholder={message("sidebar-folder-default")} value={props.state.draft().folder} aria-invalid={fieldMessage().severity === "danger"} aria-describedby="queue-folder-message" onInput={(event) => props.state.edit({ folder: event.currentTarget.value })} />
        <Button onClick={() => props.onChoose()}>{message("sidebar-choose")}</Button>
      </div>
      <FieldMessage id="queue-folder-message" severity={fieldMessage().severity} text={fieldMessage().text} />
    </div>
  );
}

function limitMessage(problem: string | undefined, isOn: boolean): { severity: "info" | "danger"; text: string } {
  if (problem !== undefined) {
    return { severity: "danger", text: problem };
  }
  return { severity: "info", text: isOn ? message("sidebar-limit-shared") : message("sidebar-no-limit") };
}

function LimitField(props: { state: SheetState }) {
  const limit = () => props.state.draft().limit;
  const problem = () => props.state.limitRefusal() ?? props.state.shown("limit");
  const fieldMessage = () => limitMessage(problem(), limit().isOn);
  /** Leaving the number without typing is not a change, so a refusal stays. */
  const change = (next: RateDraft) => isSameRate(next, limit()) || props.state.edit({ limit: next });
  return (
    <div class="bw-field">
      <label for="queue-limit">{message("sidebar-speed-limit-label")}</label>
      <RateField id="queue-limit" label={message("sidebar-speed-limit-label")} draft={limit()} isInvalid={fieldMessage().severity === "danger"} describedBy="queue-limit-message" onEdit={change} onCommit={change} />
      <FieldMessage id="queue-limit-message" severity={fieldMessage().severity} text={fieldMessage().text} />
    </div>
  );
}
