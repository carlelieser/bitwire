import { type Accessor, createMemo, createSignal } from "solid-js";

import { useCategories } from "../categories/context";
import { reasonOf } from "../engine/errors";
import type { EngineApi, JobView, RequestView } from "../engine/rpc.gen";
import { message } from "../i18n";
import type { FolderPicker } from "../shell";
import { failureDetail, failureReason } from "../request/credentials";
import { formatRate } from "../limits/rate";
import { draftOf, draftProblem, type RequestDraft, requestUpdate, type SavedRequest, savedOf, typedHeaders, typedSignIn } from "../request/model";
import { originOf } from "../request/signIn";
import { createBaselines } from "./moved";
import { type Draft, type Field, fieldsFor, isMixed, offered, problems, type Refusal, save, saveRefusal, startValue, updates } from "./model";

/** A field left untouched shows the job's value as it is now, and a value equal to it is no change. */
function createDraft(jobs: Accessor<readonly JobView[]>, onEdit: () => void) {
  const [draft, setDraft] = createSignal<Draft>({});
  const baselines = createBaselines();
  const value = (field: Field) => draft()[field] ?? startValue(jobs(), field);
  const moved = (field: Field) => baselines.movedTo(field, startValue(jobs(), field), draft()[field]);
  const placeholder = (field: Field) => (draft()[field] === undefined && isMixed(jobs(), field) ? message("edit-mixed") : "");
  const set = (field: Field, next: string) => {
    const { [field]: _dropped, ...rest } = draft();
    if (next === startValue(jobs(), field)) {
      baselines.release(field);
      setDraft(rest);
    } else {
      baselines.touch(field, startValue(jobs(), field));
      setDraft({ ...rest, [field]: next });
    }
    onEdit();
  };
  return { draft, value, placeholder, moved, set };
}

/** A cancelled pick changes nothing; a failed one, or a path that isn't valid text, shows under the field. */
function createFolderPicker(value: () => string, set: (folder: string) => void) {
  const [failure, setFailure] = createSignal<string | undefined>(undefined);
  const choose = async (pick: FolderPicker) => {
    try {
      const picked = await pick(value());
      if (picked?.kind === "chosen") {
        set(picked.path);
      } else if (picked?.kind === "not_unicode") {
        setFailure(message("edit-folder-not-unicode"));
      }
    } catch (error: unknown) {
      setFailure(message("edit-folder-picker-failed", { reason: reasonOf(error) }));
    }
  };
  return { failure, clear: () => setFailure(undefined), choose };
}

function isSameOption(first: unknown, second: unknown): boolean {
  return JSON.stringify(first) === JSON.stringify(second);
}

function movedOption(saved: () => SavedRequest, typed: () => Partial<RequestDraft>, baselines: ReturnType<typeof createBaselines>) {
  return (key: "connections" | "downloadLimit"): string | undefined => {
    const now = draftOf(saved())[key];
    if (baselines.movedTo(key, JSON.stringify(now), JSON.stringify(typed()[key])) === undefined) {
      return undefined;
    }
    const { downloadLimit: limit, maxConnections: connections } = saved();
    return key === "connections" ? (connections === undefined ? undefined : String(connections)) : limit === null || limit === undefined ? message("edit-no-limit") : formatRate(limit);
  };
}

/** The limit and the connections follow the job as it is now; the rest were read when the sheet opened. */
function createRequestState(api: EngineApi, jobs: Accessor<readonly JobView[]>, onEdit: () => void) {
  const job = () => (jobs().length === 1 ? jobs()[0] : undefined);
  const [view, setView] = createSignal<RequestView>();
  const [typed, setTyped] = createSignal<Partial<RequestDraft>>({});
  const [isLoaded, setLoaded] = createSignal(false);
  const [isUnreadable, setUnreadable] = createSignal(false);
  const [failure, setFailure] = createSignal<string | undefined>(undefined);
  const baselines = createBaselines();
  /** The site the job's link went to when the sign-in was last typed: a sign-in is for one site. */
  const [signInOrigin, setSignInOrigin] = createSignal<string>();
  const origin = () => originOf(job()?.input ?? "");
  const saved = createMemo(() => savedOf(job(), view()), undefined, { equals: isSameOption });
  const draft = createMemo(() => ({ ...draftOf(saved()), ...typed() }), undefined, { equals: isSameOption });
  const first = job();
  if (first !== undefined && first.state !== "complete") {
    api.jobGet({ id: first.id, include: ["request"] }).then(
      (reply) => {
        setView(reply.request ?? {});
        setLoaded(true);
      },
      (error: unknown) => {
        setFailure(failureReason(error));
        setUnreadable(failureDetail(error) === "credentials_unreadable");
      },
    );
  }
  /** An option typed back to what is saved is untouched again, so it follows the job. */
  const change = (next: Partial<RequestDraft>) => {
    const start: Record<string, unknown> = { ...draftOf(saved()) };
    const kept: Record<string, unknown> = { ...typed(), ...next };
    for (const key of Object.keys(next)) {
      if (isSameOption(kept[key], start[key])) {
        delete kept[key];
        baselines.release(key);
      } else {
        baselines.touch(key, JSON.stringify(start[key]));
      }
    }
    setTyped(kept as Partial<RequestDraft>);
    if ("signIn" in next) {
      setSignInOrigin(origin());
    }
    onEdit();
  };
  const scrub = () => setTyped({});
  /** The site the job's link moved to since a sign-in was typed, which that sign-in is not sent to. */
  const linkMovedTo = () => (typedSignIn(draft()) !== undefined && signInOrigin() !== origin() ? origin() : undefined);
  const update = () => {
    let change = requestUpdate(draft(), saved());
    if (linkMovedTo() !== undefined) {
      const { credentials: _unsent, ...rest } = change;
      change = rest;
    }
    if (isUnreadable() && (change.headers !== undefined || change.cookies !== undefined || change.credentials !== undefined)) {
      const { headers, cookies, credentials, ...rest } = change;
      return { ...rest, headers: headers ?? [], cookies: cookies ?? null, credentials: credentials ?? null };
    }
    return change;
  };
  return { saved, draft, isLoaded, isUnreadable, failure, change, scrub, linkMovedTo, moved: movedOption(saved, typed, baselines), update, problem: () => draftProblem(draft()) };
}

export function createEditForm(api: EngineApi, jobs: Accessor<readonly JobView[]>, onSaved: () => void) {
  const categories = useCategories();
  const [isSaving, setSaving] = createSignal(false);
  const [refused, setRefused] = createSignal<Refusal | undefined>(undefined);
  const picker = createFolderPicker(() => fields.value("folder"), (folder) => fields.set("folder", folder));
  const clearRefusal = () => {
    setRefused(undefined);
    picker.clear();
  };
  const fields = createDraft(jobs, clearRefusal);
  const request = createRequestState(api, jobs, clearRefusal);
  const typed = createMemo(() => offered(fields.draft(), jobs()), undefined, { equals: isSameOption });
  const hasRequest = () => fieldsFor(jobs()).includes("checksum");
  const calls = createMemo(() => updates(jobs(), typed(), hasRequest() ? request.update() : {}));
  const found = createMemo(() => problems(typed()));
  const isBlocked = () => refused() !== undefined && refused()?.field !== "sheet";
  const isValid = () => Object.keys(found()).length === 0 && (!hasRequest() || request.problem() === undefined);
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
  const isMoving = () => typed().name !== undefined || typed().folder !== undefined;
  return { ...fields, request, categories, isMoving, problems: found, refused, pickFailure: picker.failure, isSaving, canSave, submit, chooseFolder: picker.choose };
}

export type EditForm = ReturnType<typeof createEditForm>;
