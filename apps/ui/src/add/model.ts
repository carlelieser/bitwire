// The add dialog's state, apart from the screen (FEATURES §5 "Add dialog").

import type { CategoryItem } from "../categories/list";
import { assignCategory } from "../category/match";
import { readChecksum, trimEdge } from "../checksum/text";
import type { AddEntry, AddInput, AddOptions, EngineApi, JobView, OnDuplicate, ProbeResult, PublishedChecksum } from "../engine/rpc.gen";
import { blankDraft, draftProblem, entryOptions, type RequestDraft } from "../request/model";
import type { RequestRefusals } from "../request/refusal";
import { linkWithoutLogin } from "../request/signIn";

/** What the input box held: entries to probe, and lines that aren't inputs. */
export interface Parsed {
  inputs: string[];
  rejected: string[];
}

const ABSOLUTE_PATH = /^(\/|[A-Za-z]:[\\/]|\\\\)/;

function isInput(line: string): boolean {
  return ABSOLUTE_PATH.test(line) || (URL.canParse(line) && /^[a-z][a-z0-9+.-]*:/i.test(line));
}

/** One input per line; blank lines ignored, repeats kept once. */
export function parseInputs(text: string): Parsed {
  const lines = text.split(/\r?\n/).map((line) => line.trim()).filter((line) => line.length > 0);
  const inputs = [...new Set(lines.filter(isInput))];
  return { inputs, rejected: lines.filter((line) => !isInput(line)) };
}

export type Status =
  | { kind: "checking" }
  | { kind: "ready"; probe: ProbeResult }
  /** The engine refused an Advanced option; the refusal is on the entry, under its field. */
  | { kind: "refused"; /** What the probe found before the refusal, kept so clearing it needs no new probe. */ probe?: ProbeResult }
  | { kind: "failed"; reason: string; /** The server asked for a sign-in. */ needsSignIn?: boolean };

/** What to do with an input that is already a job. */
export type DuplicateChoice = Exclude<OnDuplicate, "error">;

export interface Entry {
  input: string;
  status: Status;
  isChecked: boolean;
  /** What was typed in the Name field; blank keeps the server's name. */
  name?: string;
  /** What was typed in the Checksum field. */
  checksum?: string;
  /** The category chosen for the row; none lets the rules decide. */
  category?: string;
  /** Set when the engine refused the row's category, which holds until the category is chosen again. */
  categoryRefusal?: string;
  /** Set when the last probe that answered was sent with the row's sign-in, which stays in later probes until it is edited. */
  isSignInProbed?: boolean;
  /** Set when a failed probe unchecked the row, so a probe that then succeeds checks it again. */
  isHeldBack?: boolean;
  /** What **Use published checksum** put in the Checksum field; once edited, the field is the person's own. */
  usedPublished?: string;
  /** Set when a job already has this input. */
  duplicate?: { of: JobView; choice: DuplicateChoice };
  /** The Advanced section's options for this row; their values are secrets and live only while the dialog is open. */
  request: RequestDraft;
  refusals: RequestRefusals;
}

export function checking(input: string, existing?: JobView): Entry {
  const entry: Entry = { input, status: { kind: "checking" }, isChecked: true, request: blankDraft(), refusals: {} };
  return existing === undefined ? entry : { ...entry, duplicate: { of: existing, choice: "skip" } };
}

/** The checked rows that add something; a skipped duplicate adds nothing. */
export function toAdd(entries: readonly Entry[]): Entry[] {
  return entries.filter((entry) => entry.isChecked && entry.duplicate?.choice !== "skip");
}

/** Whether the row's last probe was told to sign in. */
export function isAwaitingSignIn(entry: Entry): boolean {
  return entry.status.kind === "failed" && entry.status.needsSignIn === true;
}

/** Whether the row carries a checksum the engine refuses. */
export function hasBadChecksum(entry: Entry): boolean {
  return readChecksum(entry.checksum ?? "").kind === "malformed";
}

/** Whether the row is to be added with an option typed that is not a valid value. */
export function hasOptionProblem(entry: Entry): boolean {
  return toAdd([entry]).length > 0 && draftProblem(entry.request) !== undefined;
}

/** Whether the row is to be added with a checksum or an option the engine refuses, which keeps Download disabled. */
export function blocksAdding(entry: Entry): boolean {
  const isRefused = entry.status.kind === "refused" || entry.categoryRefusal !== undefined || hasOptionProblem(entry);
  return toAdd([entry]).length > 0 && (hasBadChecksum(entry) || isRefused);
}

/** The checksum published next to the row's URL, which the probe found. */
export function publishedChecksum(entry: Entry): PublishedChecksum | undefined {
  return entry.status.kind === "ready" ? entry.status.probe.publishedChecksum : undefined;
}

/** Whether the Checksum field holds what **Use published checksum** put there, unedited. */
export function isPublishedInUse(entry: Entry): boolean {
  return entry.usedPublished !== undefined && entry.checksum === entry.usedPublished;
}

/** Whether **Use published checksum** is offered: there is one, and the field is empty, so using it replaces nothing the person typed. */
export function canUsePublished(entry: Entry): boolean {
  return publishedChecksum(entry) !== undefined && trimEdge(entry.checksum ?? "") === "";
}

/** The checksum the row carries: the published one, kept as found, or the person's own. */
function checksumField(entry: Entry): Pick<AddEntry, "checksum" | "publishedChecksum"> {
  const checksum = trimEdge(entry.checksum ?? "");
  if (checksum === "") {
    return {};
  }
  return isPublishedInUse(entry) ? { publishedChecksum: checksum } : { checksum };
}

/** The input alone, or with the name, checksum, and options its row carries. */
export function addInput(entry: Entry): AddInput {
  const name = (entry.name ?? "").trim();
  const checksum = checksumField(entry);
  const options = entryOptions(entry.request);
  const isPlain = name === "" && Object.keys(checksum).length === 0;
  if (isPlain && options === undefined && entry.category === undefined) {
    return entry.input;
  }
  const own = { ...(name === "" ? {} : { name }), ...(entry.category === undefined ? {} : { category: entry.category }) };
  return { input: entry.input, ...own, ...checksum, ...(options === undefined ? {} : { options }) };
}

/** The refusal's status for a row: it keeps the probe's answer the row had. */
export function refusedStatus(entry: Entry): Status {
  const probe = probeOf(entry);
  return probe === undefined ? { kind: "refused" } : { kind: "refused", probe };
}

/** A failed probe unchecks its row (FEATURES §5 "Probe failed"); a later probe that succeeds checks it again. */
export function probed(entry: Entry, status: Status): Entry {
  if (status.kind === "failed") {
    return { ...entry, status, isChecked: false, isHeldBack: true };
  }
  if (status.kind === "ready" && entry.isHeldBack === true) {
    return { ...entry, status, isChecked: true, isHeldBack: false };
  }
  return { ...entry, status };
}

/** What the last probe that answered found; a refusal of an option keeps it. */
function probeOf(entry: Entry): ProbeResult | undefined {
  return entry.status.kind === "ready" || entry.status.kind === "refused" ? entry.status.probe : undefined;
}

/** The probe's name, else the URL's last path segment, else the input. */
export function suggestedName(entry: Entry): string {
  const found = probeOf(entry)?.suggestedName;
  if (found !== undefined) {
    return found;
  }
  const url = URL.parse(entry.input);
  const segment = url?.pathname.split("/").filter((part) => part.length > 0).pop();
  return segment === undefined ? linkWithoutLogin(entry.input) : decodeURIComponent(segment);
}

/** The name typed for the row, else the suggested one. */
export function displayName(entry: Entry): string {
  const typed = (entry.name ?? "").trim();
  return typed === "" ? suggestedName(entry) : typed;
}

/** What the engine makes the job's name from: the typed name, else the probe's, else the link's last path segment, empty when the path ends in a slash. */
function nameForRules(entry: Entry): string {
  const typed = (entry.name ?? "").trim();
  if (typed !== "") {
    return typed;
  }
  const found = probeOf(entry)?.suggestedName;
  if (found !== undefined) {
    return found;
  }
  const url = URL.parse(entry.input);
  return url === null ? linkWithoutLogin(entry.input) : decodeURIComponent(url.pathname.split("/").pop() ?? "");
}

/** The category the rules give the row now: the name the engine will save it under, and the media type its probe reported; none while the probe that names the row is still running. */
export function automaticCategory(entry: Entry, items: readonly CategoryItem[]): string | undefined {
  const isNameKnown = (entry.name ?? "").trim() !== "" || entry.status.kind !== "checking";
  if (!isNameKnown) {
    return undefined;
  }
  return assignCategory(nameForRules(entry), probeOf(entry)?.mime, items);
}

const FRIENDLY_TYPES: Record<string, string> = {
  "application/pdf": "PDF document",
  "application/zip": "ZIP archive",
  "application/x-iso9660-image": "Disk image",
  "application/octet-stream": "File",
};

/** A short type name from a MIME type; "—" when unknown. */
export function typeLabel(mime: string | undefined): string {
  if (mime === undefined) {
    return "—";
  }
  const essence = mime.split(";")[0]?.trim().toLowerCase() ?? "";
  const friendly = FRIENDLY_TYPES[essence];
  if (friendly !== undefined) {
    return friendly;
  }
  const [kind, subtype] = essence.split("/");
  const known: Record<string, string> = { video: "video", audio: "audio", image: "image", text: "text" };
  const noun = known[kind ?? ""];
  return noun === undefined ? essence : `${(subtype ?? "").toUpperCase()} ${noun}`;
}

export function isAbsoluteFolder(folder: string): boolean {
  return ABSOLUTE_PATH.test(folder.trim());
}

export interface Submission {
  entries: readonly Entry[];
  /** Blank uses the folder resolution decides. */
  folder: string;
  /** Queue id; absent leaves the engine's default queue to decide. */
  queue?: string;
  isPaused: boolean;
}

/** The rows of the call the engine refused, which added nothing. */
export class AddFailure extends Error {
  readonly failed: readonly Entry[];

  constructor(cause: unknown, failed: readonly Entry[]) {
    super("job.add failed", { cause });
    this.name = "AddFailure";
    this.failed = failed;
  }
}

/** What an add did: the jobs it made, and the rows whose options no job took. */
export interface Added {
  jobs: JobView[];
  /** Rows left out as duplicates that carried options: the job they match keeps its own. */
  notApplied: Entry[];
}

/** The ways of treating a duplicate; each is one call, since `onDuplicate` is the call's. */
const DUPLICATE_ORDER: readonly DuplicateChoice[] = ["skip", "replace", "add"];

function callOptions(submission: Submission): AddOptions {
  const folder = submission.folder.trim();
  return { ...(folder === "" ? {} : { directory: folder }), ...(submission.queue === undefined ? {} : { queue: submission.queue }) };
}

/**
 * Adds the jobs: every row in one call, each with its own options, so they
 * are added together or not at all. Rows that treat a duplicate differently
 * cannot share a call, since `onDuplicate` belongs to the call. Pauses the
 * jobs first when asked. An input that became a job since the dialog looked
 * is left out, like any other duplicate nobody chose to repeat. A refused
 * call throws an `AddFailure` naming its rows.
 */
export async function submit(api: EngineApi, submission: Submission): Promise<Added> {
  const jobs: JobView[] = [];
  const notApplied: Entry[] = [];
  for (const onDuplicate of DUPLICATE_ORDER) {
    const rows = toAdd(submission.entries).filter((entry) => (entry.duplicate?.choice ?? "skip") === onDuplicate);
    if (rows.length === 0) {
      continue;
    }
    try {
      const result = await api.jobAdd({ inputs: rows.map(addInput), options: callOptions(submission), onDuplicate });
      jobs.push(...result.jobs);
      notApplied.push(...(result.requestOptionsNotApplied ?? []).flatMap((index) => rows[index] ?? []));
    } catch (error: unknown) {
      throw new AddFailure(error, rows);
    }
  }
  if (!submission.isPaused || jobs.length === 0) {
    return { jobs, notApplied };
  }
  const paused = await api.jobPause({ ids: jobs.map((job) => job.id) });
  return { jobs: paused.jobs, notApplied };
}
