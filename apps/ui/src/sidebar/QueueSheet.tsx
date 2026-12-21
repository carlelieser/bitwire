// The sheet that creates or edits a queue (FEATURES §5 "Sidebar").

import { createMemo, createSignal, Show } from "solid-js";

import { endSentence, reasonOf } from "../engine/errors";
import { Button, FieldMessage, InlineAlert, Sheet, Stepper } from "../components";
import type { QueueView } from "../engine/rpc.gen";
import { canSave, CONCURRENCY, concurrencyValue, type DraftProblems, draftOf, draftProblems, type QueueDraft } from "./queueForm";

export interface QueueSheetProps {
  /** Absent for a new queue. */
  queue?: QueueView;
  /** Every queue, to keep names apart. */
  queues: readonly QueueView[];
  save: (queue: QueueView | undefined, draft: QueueDraft) => Promise<QueueView>;
  chooseFolder: (current: string) => Promise<string | null>;
  onClose: () => void;
}

function createSheetState(props: QueueSheetProps) {
  const initial = draftOf(props.queue);
  const [draft, setDraft] = createSignal<QueueDraft>(initial);
  const [failure, setFailure] = createSignal<string>();
  const [isSaving, setSaving] = createSignal(false);
  const others = () => props.queues.filter((queue) => queue.id !== props.queue?.id);
  const problems = createMemo(() => draftProblems(draft(), others()));
  const edit = (change: Partial<QueueDraft>) => setDraft({ ...draft(), ...change });
  /** A field's problem shows once its value differs from where it started. */
  const shown = (field: keyof QueueDraft) => (draft()[field] === initial[field] ? undefined : problems()[field]);
  const submit = async () => {
    if (!canSave(problems()) || isSaving()) {
      return;
    }
    setSaving(true);
    try {
      await props.save(props.queue, draft());
      props.onClose();
    } catch (error: unknown) {
      setFailure(reasonOf(error));
    } finally {
      setSaving(false);
    }
  };
  return { draft, edit, problems, shown, failure, isSaving, submit };
}

type SheetState = ReturnType<typeof createSheetState>;

export function QueueSheet(props: QueueSheetProps) {
  const state = createSheetState(props);
  const choose = async () => {
    const folder = await props.chooseFolder(state.draft().folder);
    if (folder !== null) {
      state.edit({ folder });
    }
  };
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === "Enter" && event.target instanceof HTMLInputElement && !event.isComposing) {
      event.preventDefault();
      void state.submit();
    }
  };
  const footer = (
    <>
      <Button onClick={() => props.onClose()}>Cancel</Button>
      <Button variant="primary" disabled={!canSave(state.problems()) || state.isSaving()} onClick={() => void state.submit()}>
        Save
      </Button>
    </>
  );
  return (
    <Sheet title={props.queue === undefined ? "New queue" : "Edit queue"} isOpen={true} onClose={() => props.onClose()} footer={footer}>
      <div class="queue-form" onKeyDown={onKeyDown}>
        <Show when={state.failure()}>{(message) => <InlineAlert severity="danger">{`Bitwire couldn't save the queue: ${endSentence(message())}`}</InlineAlert>}</Show>
        <NameField state={state} />
        <ConcurrencyField state={state} fallback={props.queue?.maxActive} />
        <FolderField state={state} onChoose={() => void choose()} />
      </div>
    </Sheet>
  );
}

function NameField(props: { state: SheetState }) {
  const problem = () => props.state.shown("name");
  return (
    <div class="bw-field">
      <label for="queue-name">Name</label>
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
      <label for="queue-concurrency">Downloads at once</label>
      <Stepper
        label="Downloads at once"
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

function folderMessage(folder: string, problems: DraftProblems): { severity: "info" | "danger"; text: string } {
  if (problems.folder !== undefined) {
    return { severity: "danger", text: problems.folder };
  }
  return { severity: "info", text: folder.trim() === "" ? "Default folder" : "New downloads in this queue go here." };
}

function FolderField(props: { state: SheetState; onChoose: () => void }) {
  const message = () => folderMessage(props.state.draft().folder, props.state.problems());
  return (
    <div class="bw-field">
      <label for="queue-folder">Folder</label>
      <div class="queue-folder">
        <input id="queue-folder" class="bw-input" spellcheck={false} placeholder="Default folder" value={props.state.draft().folder} aria-invalid={message().severity === "danger"} aria-describedby="queue-folder-message" onInput={(event) => props.state.edit({ folder: event.currentTarget.value })} />
        <Button onClick={() => props.onChoose()}>Choose…</Button>
      </div>
      <FieldMessage id="queue-folder-message" severity={message().severity} text={message().text} />
    </div>
  );
}
