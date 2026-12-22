// The edit sheet's live state: what was typed, whether a save is running,
// and what the engine refused.

import { createMemo, createSignal } from "solid-js";

import { useCategorySettings } from "../category/settings";
import { reasonOf } from "../engine/errors";
import type { EngineApi, JobView } from "../engine/rpc.gen";
import { failureReason } from "../request/credentials";
import { blankDraft, draftOf, draftProblem, type RequestDraft, requestUpdate, type SavedRequest, savedOf, typedHeaders } from "../request/model";
import { type Draft, type Field, isMixed, problems, type Refusal, save, saveRefusal, startValue, updates } from "./model";

/** What was typed per field; a value equal to the start is no change. A field not typed in follows the jobs as they change. */
function createDraft(jobs: () => readonly JobView[], onEdit: () => void) {
  const [draft, setDraft] = createSignal<Draft>({});
  const value = (field: Field) => draft()[field] ?? startValue(jobs(), field);
  const placeholder = (field: Field) => (draft()[field] === undefined && isMixed(jobs(), field) ? "Mixed" : "");
  const set = (field: Field, next: string) => {
    const { [field]: _dropped, ...rest } = draft();
    setDraft(next === startValue(jobs(), field) ? rest : { ...rest, [field]: next });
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

/** The saved request options of a one-job edit, read when it opens, and what is typed over them. */
function createRequestState(api: EngineApi, jobs: readonly JobView[], onEdit: () => void) {
  const job = jobs.length === 1 && jobs[0]?.state !== "complete" ? jobs[0] : undefined;
  const [saved, setSaved] = createSignal<SavedRequest>(savedOf(job, undefined));
  const [draft, setDraft] = createSignal<RequestDraft>(draftOf(saved()));
  const [isLoaded, setLoaded] = createSignal(false);
  const [failure, setFailure] = createSignal<string | undefined>(undefined);
  if (job !== undefined) {
    api.jobGet({ id: job.id, include: ["request"] }).then(
      (view) => {
        const read = savedOf(job, view.request);
        setSaved(read);
        setDraft((typed) => ({ ...draftOf(read), connections: typed.connections, downloadLimit: typed.downloadLimit }));
        setLoaded(true);
      },
      (error: unknown) => setFailure(failureReason(error)),
    );
  }
  const change = (next: Partial<RequestDraft>) => {
    setDraft({ ...draft(), ...next });
    onEdit();
  };
  const scrub = () => setDraft(blankDraft());
  return { saved, draft, isLoaded, failure, change, scrub, update: () => requestUpdate(draft(), saved()), problem: () => draftProblem(draft()) };
}

export function createEditForm(api: EngineApi, jobs: () => readonly JobView[], onSaved: () => void) {
  const categories = useCategorySettings(api);
  const [isSaving, setSaving] = createSignal(false);
  const [refused, setRefused] = createSignal<Refusal | undefined>(undefined);
  const picker = createFolderPicker(() => fields.value("folder"), (folder) => fields.set("folder", folder));
  const clearRefusal = () => {
    setRefused(undefined);
    picker.clear();
  };
  const fields = createDraft(jobs, clearRefusal);
  const request = createRequestState(api, jobs(), clearRefusal);
  const calls = createMemo(() => updates(jobs(), fields.draft(), request.update()));
  const found = createMemo(() => problems(fields.draft()));
  const isBlocked = () => refused() !== undefined && refused()?.field !== "sheet";
  const isValid = () => Object.keys(found()).length === 0 && request.problem() === undefined;
  const canSave = () => calls().length > 0 && isValid() && !isSaving() && !isBlocked();
  const submit = async () => {
    if (!canSave()) {
      return;
    }
    setSaving(true);
    try {
      await save(api, calls());
      request.scrub();
      onSaved();
    } catch (error: unknown) {
      setRefused(saveRefusal(fields.draft(), error, typedHeaders(request.draft())));
    } finally {
      setSaving(false);
    }
  };
  const isMoving = () => fields.draft().name !== undefined || fields.draft().folder !== undefined;
  return { ...fields, request, categories, isMoving, problems: found, refused, pickFailure: picker.failure, isSaving, canSave, submit, chooseFolder: picker.choose };
}

export type EditForm = ReturnType<typeof createEditForm>;
