// The edit sheet's live state: what was typed, whether a save is running,
// and what the engine refused.

import { createMemo, createSignal } from "solid-js";

import { reasonOf } from "../engine/errors";
import type { EngineApi, JobView } from "../engine/rpc.gen";
import { type Draft, type Field, isMixed, problems, type Refusal, refusal, save, startValue, updates } from "./model";

/** What was typed per field; a value equal to the start is no change. */
function createDraft(jobs: readonly JobView[], onEdit: () => void) {
  const [draft, setDraft] = createSignal<Draft>({});
  const value = (field: Field) => draft()[field] ?? startValue(jobs, field);
  const placeholder = (field: Field) => (draft()[field] === undefined && isMixed(jobs, field) ? "Mixed" : "");
  const set = (field: Field, next: string) => {
    const { [field]: _dropped, ...rest } = draft();
    setDraft(next === startValue(jobs, field) ? rest : { ...rest, [field]: next });
    onEdit();
  };
  return { draft, value, placeholder, set };
}

/** The folder picker: a cancelled pick changes nothing, a failed one is shown under the field. */
function createFolderPicker(value: () => string, set: (folder: string) => void) {
  const [failure, setFailure] = createSignal<string | undefined>(undefined);
  const choose = async (pick: (current: string) => Promise<string | null>) => {
    try {
      const picked = await pick(value());
      if (picked !== null) {
        set(picked);
      }
    } catch (error: unknown) {
      setFailure(`Bitwire couldn't open the folder picker: ${reasonOf(error)}`);
    }
  };
  return { failure, clear: () => setFailure(undefined), choose };
}

export function createEditForm(api: EngineApi, jobs: readonly JobView[], onSaved: () => void) {
  const [isSaving, setSaving] = createSignal(false);
  const [refused, setRefused] = createSignal<Refusal | undefined>(undefined);
  const picker = createFolderPicker(() => fields.value("folder"), (folder) => fields.set("folder", folder));
  const fields = createDraft(jobs, () => {
    setRefused(undefined);
    picker.clear();
  });
  const calls = createMemo(() => updates(jobs, fields.draft()));
  const found = createMemo(() => problems(fields.draft()));
  const isBlocked = () => refused() !== undefined && refused()?.field !== "sheet";
  const canSave = () => calls().length > 0 && Object.keys(found()).length === 0 && !isSaving() && !isBlocked();
  const submit = async () => {
    if (!canSave()) {
      return;
    }
    setSaving(true);
    try {
      await save(api, calls());
      onSaved();
    } catch (error: unknown) {
      setRefused(refusal(fields.draft(), error));
    } finally {
      setSaving(false);
    }
  };
  return { ...fields, problems: found, refused, pickFailure: picker.failure, isSaving, canSave, submit, chooseFolder: picker.choose };
}

export type EditForm = ReturnType<typeof createEditForm>;
