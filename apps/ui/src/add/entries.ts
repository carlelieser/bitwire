// The add dialog's entries: parsed from the typed text, each probed once on
// a connection.

import { batch, createSignal, onCleanup, untrack } from "solid-js";

import { BROWSER_SCHEDULER } from "../engine/scheduler";
import { AUTOMATIC } from "../category/match";
import type { EngineApi } from "../engine/rpc.gen";
import { blankDraft, hasWholeSignIn, type RequestDraft } from "../request/model";
import { type OptionField, type RequestRefusals, withoutRefusal } from "../request/refusal";
import { checking, type DuplicateChoice, type Entry, isAwaitingSignIn, isLinkTooLong, isTorrentInput, parseInputs, probed, publishedChecksum, refusedStatus, type Status, unavailable } from "./model";
import { createDuplicateCheck, type DuplicateCheckDeps } from "./duplicates";
import { createProber, PROBE_DELAY_MS, type Update } from "./prober";
import { createRowStore, type RowReader, type RowStore } from "./rows";

/** The options `job.probe` carries; connections only apply to the job. */
const PROBED_OPTIONS: readonly (keyof RequestDraft)[] = ["headers", "cookies", "userAgent", "referrer"];

/** Whether `change` ticks Allow sending it unencrypted on a sign-in that was not allowed to go that way before. */
function allowsUnencrypted(before: RequestDraft["signIn"] | undefined, change: Partial<RequestDraft>): boolean {
  const after = change.signIn;
  const wasAllowed = before?.kind === "set" && before.value.allowUnencrypted;
  return after?.kind === "set" && after.value.allowUnencrypted && !wasAllowed;
}

/** What a person does to one row. */
function entryEdits(update: Update) {
  /** Checking a row again lets it be sent again, unless its link is too long; a link can't be edited in its row. An unavailable row stays as it is. */
  const toggle = (input: string) =>
    update(input, (entry) => {
      if (entry.status.kind === "unavailable") return entry;
      const { sizeRefusal, ...rest } = entry;
      const kept = isLinkTooLong(input) ? { sizeRefusal } : {};
      return { ...rest, ...kept, isChecked: !entry.isChecked, isHeldBack: false };
    });
  const choose = (input: string, choice: DuplicateChoice) =>
    update(input, (entry) => (entry.duplicate === undefined ? entry : { ...entry, duplicate: { ...entry.duplicate, choice } }));
  /** Overwrite replaces the file of the typed name, so a cleared name lets go of it. */
  const setName = (input: string, name: string) => update(input, (entry) => ({ ...entry, name, ...(name.trim() === "" ? { isOverwriting: false } : {}) }));
  const setOverwrite = (input: string, isOverwriting: boolean) => update(input, (entry) => ({ ...entry, isOverwriting }));
  /** A row's category decides its folder, and Overwrite names the file of one folder, so a new category lets go of it. */
  const setCategory = (input: string, category: string) =>
    update(input, (entry) => {
      const { category: _chosen, categoryRefusal: _refused, ...rest } = entry;
      return category === AUTOMATIC ? { ...rest, isOverwriting: false } : { ...rest, category, isOverwriting: false };
    });
  const refuseCategory = (input: string, categoryRefusal: string) => update(input, (entry) => ({ ...entry, categoryRefusal }));
  /** A row whose call was too large to send: unchecked, saying so, so the other rows can be sent. */
  const refuseSize = (input: string, sizeRefusal: string) => update(input, (entry) => ({ ...entry, isChecked: false, sizeRefusal }));
  const setChecksum = (input: string, checksum: string) => update(input, (entry) => ({ ...entry, checksum }));
  const usePublished = (input: string) =>
    update(input, (entry) => {
      const published = publishedChecksum(entry)?.checksum;
      return published === undefined ? entry : { ...entry, checksum: published, usedPublished: published };
    });
  const setRequest = (input: string, change: Partial<RequestDraft>) =>
    update(input, (entry) => ({ ...entry, request: { ...entry.request, ...change }, ...("signIn" in change ? { isSignInProbed: false } : {}) }));
  /** An edited option's old refusal no longer stands. */
  const edited = (input: string, field: OptionField) => update(input, (entry) => ({ ...entry, refusals: withoutRefusal(entry.refusals, field) }));
  return { toggle, choose, setName, setOverwrite, setCategory, refuseCategory, refuseSize, setChecksum, usePublished, setRequest, edited };
}

/** What the dialog does to the list as a whole. */
function rowActions(rows: RowStore, cancel: (input: string) => boolean) {
  /** A new folder or queue changes where every row goes, and Overwrite names the file of one folder. */
  const forgetOverwrites = () => rows.updateAll((entry) => (entry.isOverwriting === true ? { ...entry, isOverwriting: false } : entry));
  /** Forgets every secret typed: the options of every row, once they have been sent. */
  const scrub = () => rows.updateAll((entry) => ({ ...entry, request: blankDraft() }));
  /** Puts the engine's refusal of an option on the row it concerned; an edit still waiting for its probe leaves the row's older answer behind, which is not kept. */
  const refuse = (input: string, refusals: RequestRefusals) => {
    const isStale = cancel(input);
    const statusOf = (entry: Entry): Status => (isStale ? { kind: "refused" } : refusedStatus(entry));
    rows.update(input, (entry) => ({ ...entry, status: statusOf(entry), refusals }));
  };
  return { scrub, refuse, forgetOverwrites };
}

/** Statuses a new connection leaves as they are: a row the engine can never take, and one whose refusal stands under its field. */
const KEPT_ON_RETURN: ReadonlySet<Status["kind"]> = new Set(["unavailable", "refused"]);

/** Whether the row is probed again once the engine is back on a new connection, since what it found may have changed (P-147). */
function isProbedOnReturn(entry: Entry | undefined): entry is Entry {
  if (entry === undefined || KEPT_ON_RETURN.has(entry.status.kind)) {
    return false;
  }
  return !isLinkTooLong(entry.input) && !isTorrentInput(entry.input);
}

/** Runs `probeAll` once for each new connection, on the `events.resync` it brings (A-130); a session told again keeps its answers, and the prober drops what an old connection answers late. */
function probeOnReturn(transport: DuplicateCheckDeps["transport"], probeAll: () => void) {
  let probedOn = transport?.generation?.();
  const resynced = () => {
    const current = transport?.generation?.();
    if (current !== probedOn) {
      probedOn = current;
      probeAll();
    }
  };
  const stop = transport?.listen((notification) => notification.method === "events.resync" && resynced());
  onCleanup(() => stop?.());
}

/** The row whose name and checksum show: the one picked, or the only one. */
export function createSelection(rows: RowReader) {
  const [picked, select] = createSignal<string | undefined>(undefined);
  const only = () => {
    const order = rows.order();
    return order.length === 1 ? rows.row(order[0] as string) : undefined;
  };
  const selected = () => {
    const input = picked();
    return (input === undefined ? undefined : rows.row(input)) ?? only();
  };
  return { selected, select };
}

interface Parsing {
  rows: RowStore;
  cancel: (input: string) => boolean;
  probeNew: (input: string) => void;
  setRejected: (inputs: string[]) => void;
  duplicates: Pick<ReturnType<typeof createDuplicateCheck>, "rowsChanged">;
}

/** Makes the rows the text names, each line once, in a set, so a paste of thousands of links costs work in proportion to them; probes the new ones. */
function createParse({ rows, cancel, probeNew, setRejected, duplicates }: Parsing): (text: string) => void {
  const parseRows = (text: string) =>
    batch(() => {
      const parsed = parseInputs(text);
      const kept = new Set(parsed.inputs);
      const known = new Set(untrack(rows.order));
      [...known].filter((input) => !kept.has(input)).forEach(cancel);
      rows.replace(parsed.inputs, checking);
      setRejected(parsed.rejected);
      parsed.inputs.filter((input) => !known.has(input) && !isLinkTooLong(input) && !isTorrentInput(input)).forEach(probeNew);
    });
  return (text) => {
    parseRows(text);
    duplicates.rowsChanged();
  };
}

/** What is typed; editing parses it again after a pause. */
function createTypedText(initial: string, parse: (text: string) => void) {
  const [text, setText] = createSignal(initial);
  let timer: ReturnType<typeof setTimeout> | undefined;
  const edit = (next: string) => {
    setText(next);
    clearTimeout(timer);
    timer = setTimeout(() => parse(text()), PROBE_DELAY_MS);
  };
  onCleanup(() => clearTimeout(timer));
  const replace = (next: string) => {
    clearTimeout(timer);
    setText(next);
    parse(next);
  };
  /** Adds lines to what is typed, and checks them at once. */
  const append = (more: string) => replace(`${text().trimEnd()}\n${more}`);
  /** Takes rows out of the dialog, as an add that sent them does. */
  const drop = (inputs: readonly string[]) => {
    const gone = new Set(inputs);
    replace(text().split(/\r?\n/).filter((line) => !gone.has(line.trim())).join("\n"));
  };
  return { text, edit, append, drop };
}

interface RequestEdits {
  peek: (input: string) => Entry | undefined;
  update: Update;
  probe: (input: string, isNow?: boolean) => void;
  reprobe: (input: string) => void;
}

/** Edits to a row's options that may make it probe again. */
function requestEdits({ peek, update, probe, reprobe }: RequestEdits) {
  const edits = entryEdits(update);
  /** The edit that clears a row's last refusal lets it go ahead: as the probe found it, unless the edit changes what a probe sends. */
  const edited = (input: string, field: OptionField) => {
    const entry = peek(input);
    edits.edited(input, field);
    if (entry?.status.kind !== "refused" || Object.keys(withoutRefusal(entry.refusals, field)).length > 0) {
      return;
    }
    if (entry.status.probe === undefined || PROBED_OPTIONS.some((option) => option === field)) {
      reprobe(input);
      return;
    }
    const answer = entry.status.probe;
    update(input, (row) => probed(row, { kind: "ready", probe: answer }));
  };
  /** Whether a row is held by its sign-in: waiting for one, or refused with the one that was sent. */
  const isWaitingOnSignIn = (entry: Entry) => {
    const isHeld = isAwaitingSignIn(entry) || entry.status.kind === "checking" || entry.status.kind === "refused";
    return isHeld && hasWholeSignIn(entry.request);
  };
  /** Changes a row's options; those the probe sends make it probe again. */
  const changeRequest = (input: string, change: Partial<RequestDraft>) => {
    const before = peek(input)?.request.signIn;
    edits.setRequest(input, change);
    if (PROBED_OPTIONS.some((option) => option in change)) {
      reprobe(input);
    }
    const entry = peek(input);
    if (entry !== undefined && allowsUnencrypted(before, change) && isWaitingOnSignIn(entry)) {
      probe(input, true);
    }
  };
  /** Focus left a row's sign-in fields: a row waiting for a sign-in that is now whole probes with it. */
  const signInDone = (input: string) => {
    const entry = peek(input);
    if (entry !== undefined && isAwaitingSignIn(entry) && hasWholeSignIn(entry.request)) {
      probe(input, true);
    }
  };
  return { ...edits, edited, changeRequest, signInDone };
}

/** Entries parsed from the text, each probed once; editing re-parses after a pause. */
export function createEntries(api: EngineApi, initial: string, around: Pick<DuplicateCheckDeps, "scheduler" | "transport"> = { scheduler: BROWSER_SCHEDULER }) {
  const rows = createRowStore();
  const [rejected, setRejected] = createSignal<string[]>([]);
  const peek = (input: string) => untrack(() => rows.row(input));
  const { probe, probeNew, reprobe, cancel, show } = createProber(api, peek, rows.update);
  const duplicates = createDuplicateCheck({ api, rows, ...around });
  probeOnReturn(around.transport, () => untrack(rows.order).filter((input) => isProbedOnReturn(peek(input))).forEach(probeNew));
  const parse = createParse({ rows, cancel, probeNew, setRejected, duplicates });
  const typed = createTypedText(initial, parse);
  parse(initial);
  const edits = requestEdits({ peek, update: rows.update, probe, reprobe });
  /** The row's **Retry** or **Sign in**: probes again, with its sign-in when one is typed. */
  const retry = (input: string) => probe(input, true);
  /** The engine refused the row as a torrent this build does not add; it is marked as the dialog marks those it finds. */
  const markUnavailable = (input: string) => rows.update(input, unavailable);
  /** The rows drawn in the list and the one selected, whose probes go before the other rows still waiting. */
  const showing = show;
  return { ...typed, entries: rows.entries, order: rows.order, row: rows.row, first: rows.first, rejected, duplicates, probe, retry, markUnavailable, showing, ...rowActions(rows, cancel), ...edits };
}
