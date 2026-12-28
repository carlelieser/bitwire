import type { CategoryItem } from "../categories/list";
import { assignCategory } from "../category/match";
import { readChecksum, trimEdge } from "../checksum/text";
import type { AddEntry, AddInput, ConnectionLimit, JobView, OnDuplicate, OptionsChange, ProbeResult, PublishedChecksum } from "../engine/rpc.gen";
import { blankDraft, draftProblem, entryOptions, type RequestDraft } from "../request/model";
import type { RequestRefusals } from "../request/refusal";
import { message } from "../i18n";
import { linkWithoutLogin } from "../request/signIn";

export interface Parsed {
  inputs: string[];
  rejected: string[];
}

const ABSOLUTE_PATH = /^(\/|[A-Za-z]:[\\/]|\\\\)/;

function isInput(line: string): boolean {
  return ABSOLUTE_PATH.test(line) || (URL.canParse(line) && /^[a-z][a-z0-9+.-]*:/i.test(line));
}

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
  /** A magnet link or a local `.torrent` file while this build has no torrents: never probed, checked, or sent. */
  | { kind: "unavailable" };

export type Busy = { kind: "connections"; limit: ConnectionLimit } | { kind: "quiet"; retryAt: number };

export type DuplicateOf = Pick<JobView, "id" | "state">;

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

export function linkTooLong(): string {
  return message("add-link-too-long");
}

export function isLinkTooLong(input: string): boolean {
  return input.length > MAX_INPUT_BYTES / 3 && ENCODER.encode(input).length > MAX_INPUT_BYTES;
}

export function checking(input: string): Entry {
  if (isLinkTooLong(input)) {
    return { input, status: { kind: "checking" }, isChecked: false, sizeRefusal: linkTooLong(), request: blankDraft(), refusals: {} };
  }
  const entry: Entry = { input, status: { kind: "checking" }, isChecked: true, request: blankDraft(), refusals: {} };
  return isTorrentInput(input) ? unavailable(entry) : entry;
}

/** Whether the input is a magnet link or a local `.torrent` file, which this build does not add; a web link to a torrent downloads as a file. */
export function isTorrentInput(input: string): boolean {
  return /^magnet:/i.test(input) || (ABSOLUTE_PATH.test(input) && /\.torrent$/i.test(input));
}

export function unavailable(entry: Entry): Entry {
  return { ...entry, status: { kind: "unavailable" }, isChecked: false, isHeldBack: false };
}

export function isToAdd(entry: Entry): boolean {
  return entry.isChecked && entry.duplicate?.choice !== "skip";
}

/** No state the person can change by ticking it (a torrent, a failed probe, a link too long) makes the row addable. */
export function canBeDownloaded(entry: Entry): boolean {
  return entry.status.kind !== "unavailable" && entry.status.kind !== "failed" && entry.sizeRefusal === undefined;
}

export function toAdd(entries: readonly Entry[]): Entry[] {
  return entries.filter(isToAdd);
}

export function isAwaitingSignIn(entry: Entry): boolean {
  return entry.status.kind === "failed" && entry.status.needsSignIn === true;
}

export function hasBadChecksum(entry: Entry): boolean {
  return readChecksum(entry.checksum ?? "").kind === "malformed";
}

export function hasOptionProblem(entry: Entry): boolean {
  return toAdd([entry]).length > 0 && draftProblem(entry.request) !== undefined;
}

export function blocksAdding(entry: Entry): boolean {
  const isRefused = entry.status.kind === "refused" || entry.categoryRefusal !== undefined || hasOptionProblem(entry);
  const isUnsendable = hasBadChecksum(entry) || entry.sizeRefusal !== undefined;
  return toAdd([entry]).length > 0 && (isUnsendable || isRefused);
}

export function publishedChecksum(entry: Entry): PublishedChecksum | undefined {
  return entry.status.kind === "ready" ? entry.status.probe.publishedChecksum : undefined;
}

export function isPublishedInUse(entry: Entry): boolean {
  return entry.usedPublished !== undefined && entry.checksum === entry.usedPublished;
}

/** Offered only while the field is empty, so using it replaces nothing the person typed. */
export function canUsePublished(entry: Entry): boolean {
  return publishedChecksum(entry) !== undefined && trimEdge(entry.checksum ?? "") === "";
}

function checksumField(entry: Entry): Pick<AddEntry, "checksum" | "publishedChecksum"> {
  const checksum = trimEdge(entry.checksum ?? "");
  if (checksum === "") {
    return {};
  }
  return isPublishedInUse(entry) ? { publishedChecksum: checksum } : { checksum };
}

export function typedName(entry: Entry): string {
  return (entry.name ?? "").trim();
}

/** Overwrite replaces the file of the row's own name, which a server's suggestion would change. */
export function canOverwrite(entry: Entry): boolean {
  return typedName(entry) !== "";
}

export function isOverwritten(entry: Entry): boolean {
  return entry.isOverwriting === true && canOverwrite(entry);
}

function ownOptions(entry: Entry): OptionsChange | undefined {
  const options = entryOptions(entry.request);
  return isOverwritten(entry) ? { ...options, conflict: "overwrite" } : options;
}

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

export function refusedStatus(entry: Entry): Status {
  const probe = probeOf(entry);
  return probe === undefined ? { kind: "refused" } : { kind: "refused", probe };
}

const ADDABLE: ReadonlySet<Status["kind"]> = new Set(["ready", "busy"]);

/** A failed probe unchecks its row (FEATURES §5 "Probe failed"); a later one that succeeds or finds the host busy checks it again. */
export function probed(entry: Entry, status: Status): Entry {
  if (status.kind === "failed") {
    return { ...entry, status, isChecked: false, isHeldBack: true };
  }
  if (ADDABLE.has(status.kind) && entry.isHeldBack === true) {
    return { ...entry, status, isChecked: true, isHeldBack: false };
  }
  return { ...entry, status };
}

function probeOf(entry: Entry): ProbeResult | undefined {
  return entry.status.kind === "ready" || entry.status.kind === "refused" ? entry.status.probe : undefined;
}

export function suggestedName(entry: Entry): string {
  const found = probeOf(entry)?.suggestedName;
  if (found !== undefined) {
    return found;
  }
  const url = URL.parse(entry.input);
  const segment = url?.pathname.split("/").filter((part) => part.length > 0).pop();
  return segment === undefined ? linkWithoutLogin(entry.input) : decodeURIComponent(segment);
}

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

/** None while the probe that names the row is still running. */
export function automaticCategory(entry: Entry, items: readonly CategoryItem[]): string | undefined {
  const isNameKnown = (entry.name ?? "").trim() !== "" || entry.status.kind !== "checking";
  if (!isNameKnown) {
    return undefined;
  }
  return assignCategory(nameForRules(entry), probeOf(entry)?.mime, items);
}

const FRIENDLY_IDS: Record<string, string> = {
  "application/pdf": "add-type-pdf",
  "application/zip": "add-type-zip",
  "application/x-iso9660-image": "add-type-disk-image",
  "application/octet-stream": "add-type-file",
};

const NOUN_IDS: Readonly<Record<string, string>> = {
  video: "add-type-video",
  audio: "add-type-audio",
  image: "add-type-image",
};

export function typeLabel(mime: string | undefined): string {
  if (mime === undefined) {
    return "—";
  }
  const essence = mime.split(";")[0]?.trim().toLowerCase() ?? "";
  const friendlyId = FRIENDLY_IDS[essence];
  if (friendlyId !== undefined) {
    return message(friendlyId);
  }
  const [kind, subtype] = essence.split("/");
  if (kind === "text") {
    return `${(subtype ?? "").toUpperCase()} ${message("add-type-text")}`;
  }
  const nounId = NOUN_IDS[kind ?? ""];
  return nounId === undefined ? essence : `${(subtype ?? "").toUpperCase()} ${message(nounId)}`;
}

export function isAbsoluteFolder(folder: string): boolean {
  return ABSOLUTE_PATH.test(folder.trim());
}
