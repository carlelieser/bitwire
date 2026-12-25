// The add dialog's state, apart from the screen (FEATURES §5 "Add dialog").

import type { CategoryItem } from "../categories/list";
import { assignCategory } from "../category/match";
import { readChecksum, trimEdge } from "../checksum/text";
import type { AddEntry, AddInput, ConnectionLimit, JobView, OnDuplicate, OptionsChange, ProbeResult, PublishedChecksum } from "../engine/rpc.gen";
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
  | { kind: "failed"; reason: string; /** The server asked for a sign-in. */ needsSignIn?: boolean }
  /** The engine sent no probe, as no connection came free or the server asked to wait; the row stays checked. */
  | { kind: "busy"; why: Busy }
  /** A magnet link or a local `.torrent` file while this build has no torrents (FEATURES F-2.10): never probed, checked, or sent. */
  | { kind: "unavailable" };

/** Why the engine sent no probe: every connection `limit` allows was in use by other downloads, or the server asked to wait until `retryAt` (Unix seconds). */
export type Busy = { kind: "connections"; limit: ConnectionLimit } | { kind: "quiet"; retryAt: number };

/** The job a duplicate row matches, as much of it as the row shows. */
export type DuplicateOf = Pick<JobView, "id" | "state">;

/** What to do with an input that is already a job. */
export type DuplicateChoice = Exclude<OnDuplicate, "error">;

export interface Entry {
  input: string;
  status: Status;
  isChecked: boolean;
  /** What was typed in the Name field; blank keeps the server's name. */
  name?: string;
  /** Set when **Overwrite** is checked: the file of the typed name is replaced, not numbered around. */
  isOverwriting?: boolean;
  /** What was typed in the Checksum field. */
  checksum?: string;
  /** The category chosen for the row; none lets the rules decide. */
  category?: string;
  /** Set when the engine refused the row's category, which holds until the category is chosen again. */
  categoryRefusal?: string;
  /** Set when the last probe that answered was sent with the row's sign-in, which stays in later probes until it is edited. */
  isSignInProbed?: boolean;
  /** Set when a failed probe unchecked the row, so a probe that then succeeds or finds the host busy checks it again. */
  isHeldBack?: boolean;
  /** What **Use published checksum** put in the Checksum field; once edited, the field is the person's own. */
  usedPublished?: string;
  /** Set when a job already has this input: which job, and its state. */
  duplicate?: { of: DuplicateOf; choice: DuplicateChoice };
  /** Why the row can't be sent as it is: its link is longer than the engine takes, or its call was too large to send. */
  sizeRefusal?: string;
  /** The Advanced section's options for this row; their values are secrets and live only while the dialog is open. */
  request: RequestDraft;
  refusals: RequestRefusals;
}

/** The most bytes of a link the engine takes (ARCHITECTURE §9.2 "A job's texts are bounded"). */
export const MAX_INPUT_BYTES = 64 * 1024;

const ENCODER = new TextEncoder();

/** What a row whose link is longer than the engine takes says. */
export const LINK_TOO_LONG = "Links may be at most 64 KiB.";

/** Whether the row's link is longer than the engine takes, so it is neither probed nor sent. */
export function isLinkTooLong(input: string): boolean {
  return input.length > MAX_INPUT_BYTES / 3 && ENCODER.encode(input).length > MAX_INPUT_BYTES;
}

export function checking(input: string): Entry {
  if (isLinkTooLong(input)) {
    return { input, status: { kind: "checking" }, isChecked: false, sizeRefusal: LINK_TOO_LONG, request: blankDraft(), refusals: {} };
  }
  const entry: Entry = { input, status: { kind: "checking" }, isChecked: true, request: blankDraft(), refusals: {} };
  return isTorrentInput(input) ? unavailable(entry) : entry;
}

/** Whether the input is a magnet link or a local `.torrent` file, which this build does not add; a web link to a torrent downloads as a file. */
export function isTorrentInput(input: string): boolean {
  return /^magnet:/i.test(input) || (ABSOLUTE_PATH.test(input) && /\.torrent$/i.test(input));
}

/** The row marked as a torrent this build does not add: unchecked for good, and never probed. */
export function unavailable(entry: Entry): Entry {
  return { ...entry, status: { kind: "unavailable" }, isChecked: false, isHeldBack: false };
}

/** Whether the row is checked and adds something; a skipped duplicate adds nothing. */
export function isToAdd(entry: Entry): boolean {
  return entry.isChecked && entry.duplicate?.choice !== "skip";
}

/** Whether the row can be downloaded as it is: no state the person can change by ticking it (a torrent this build does not add, a failed probe, a link the engine can't take) makes it addable. */
export function canBeDownloaded(entry: Entry): boolean {
  return entry.status.kind !== "unavailable" && entry.status.kind !== "failed" && entry.sizeRefusal === undefined;
}

/** The checked rows that add something. */
export function toAdd(entries: readonly Entry[]): Entry[] {
  return entries.filter(isToAdd);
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
  const isUnsendable = hasBadChecksum(entry) || entry.sizeRefusal !== undefined;
  return toAdd([entry]).length > 0 && (isUnsendable || isRefused);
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

/** The name typed for the row; blank keeps the server's. */
export function typedName(entry: Entry): string {
  return (entry.name ?? "").trim();
}

/** Whether **Overwrite** can be chosen: it replaces the file of the row's own name, which a server's suggestion would change. */
export function canOverwrite(entry: Entry): boolean {
  return typedName(entry) !== "";
}

/** Whether the row replaces a file of its typed name when it is added. */
export function isOverwritten(entry: Entry): boolean {
  return entry.isOverwriting === true && canOverwrite(entry);
}

/** The row's own options: what was typed in Advanced, and its conflict policy when it overwrites. */
function ownOptions(entry: Entry): OptionsChange | undefined {
  const options = entryOptions(entry.request);
  return isOverwritten(entry) ? { ...options, conflict: "overwrite" } : options;
}

/** The input alone, or with the name, checksum, and options its row carries. */
export function addInput(entry: Entry): AddInput {
  const name = typedName(entry);
  const checksum = checksumField(entry);
  const options = ownOptions(entry);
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

/** Answers that let a row be added: a probe that succeeded, or one the engine did not send. */
const ADDABLE: ReadonlySet<Status["kind"]> = new Set(["ready", "busy"]);

/** A failed probe unchecks its row (FEATURES §5 "Probe failed"); a later probe that succeeds or finds the host busy checks it again. */
export function probed(entry: Entry, status: Status): Entry {
  if (status.kind === "failed") {
    return { ...entry, status, isChecked: false, isHeldBack: true };
  }
  if (ADDABLE.has(status.kind) && entry.isHeldBack === true) {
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
