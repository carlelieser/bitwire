// The add dialog's state, apart from the screen (FEATURES §5 "Add dialog").

import { readChecksum, trimEdge } from "../checksum/text";
import type { AddEntry, AddInput, AddOptions, EngineApi, JobView, OnDuplicate, ProbeResult, PublishedChecksum } from "../engine/rpc.gen";
import { addedConnections, blankDraft, connectionsProblem, optionsKey, requestParams, type RequestDraft, type RequestRefusals } from "../request/model";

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
  | { kind: "refused" }
  | { kind: "failed"; reason: string };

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

/** Whether the row carries a checksum the engine refuses. */
export function hasBadChecksum(entry: Entry): boolean {
  return readChecksum(entry.checksum ?? "").kind === "malformed";
}

/** Whether the row is to be added with a checksum or an option the engine refuses, which keeps Download disabled. */
export function blocksAdding(entry: Entry): boolean {
  const isRefused = entry.status.kind === "refused" || connectionsProblem(entry.request) !== undefined;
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

/** The input alone, or with the name and checksum its row carries. */
export function addInput(entry: Entry): AddInput {
  const name = (entry.name ?? "").trim();
  const checksum = checksumField(entry);
  if (name === "" && Object.keys(checksum).length === 0) {
    return entry.input;
  }
  return { input: entry.input, ...(name === "" ? {} : { name }), ...checksum };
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

/** The probe's name, else the URL's last path segment, else the input. */
export function suggestedName(entry: Entry): string {
  if (entry.status.kind === "ready" && entry.status.probe.suggestedName !== undefined) {
    return entry.status.probe.suggestedName;
  }
  const url = URL.parse(entry.input);
  const segment = url?.pathname.split("/").filter((part) => part.length > 0).pop();
  return segment === undefined ? entry.input : decodeURIComponent(segment);
}

/** The name typed for the row, else the suggested one. */
export function displayName(entry: Entry): string {
  const typed = (entry.name ?? "").trim();
  return typed === "" ? suggestedName(entry) : typed;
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

/** The jobs a refused or failed call left unadded, and those earlier calls had added. */
export class AddFailure extends Error {
  readonly added: JobView[];
  readonly failed: readonly Entry[];

  constructor(cause: unknown, added: JobView[], failed: readonly Entry[]) {
    super("job.add failed", { cause });
    this.name = "AddFailure";
    this.added = added;
    this.failed = failed;
  }
}

const DUPLICATE_ORDER: readonly DuplicateChoice[] = ["skip", "replace", "add"];

interface Group {
  onDuplicate: DuplicateChoice;
  entries: Entry[];
}

/** Rows that treat duplicates alike and carry the same options go in one `job.add`. */
function groupsOf(entries: readonly Entry[]): Group[] {
  const groups = new Map<string, Group>();
  for (const entry of toAdd(entries)) {
    const onDuplicate = entry.duplicate?.choice ?? "skip";
    const key = `${onDuplicate}|${optionsKey(entry.request)}`;
    const group = groups.get(key) ?? { onDuplicate, entries: [] };
    group.entries.push(entry);
    groups.set(key, group);
  }
  return [...groups.values()].sort((left, right) => DUPLICATE_ORDER.indexOf(left.onDuplicate) - DUPLICATE_ORDER.indexOf(right.onDuplicate));
}

function optionsOf(submission: Submission, group: Group): AddOptions {
  const folder = submission.folder.trim();
  const request = group.entries[0]?.request ?? blankDraft();
  const maxConnections = addedConnections(request);
  return {
    ...(folder === "" ? {} : { directory: folder }),
    ...(submission.queue === undefined ? {} : { queue: submission.queue }),
    ...requestParams(request),
    ...(maxConnections === undefined ? {} : { maxConnections }),
  };
}

/**
 * Adds the jobs, one call per way of treating duplicates and set of options,
 * pausing them first when asked; returns them as added. An input that became
 * a job since the dialog looked is left out, like any other duplicate nobody
 * chose to repeat. A refused call throws an `AddFailure` naming what earlier
 * calls had already added.
 */
export async function submit(api: EngineApi, submission: Submission): Promise<JobView[]> {
  const added: JobView[] = [];
  for (const group of groupsOf(submission.entries)) {
    try {
      const result = await api.jobAdd({ inputs: group.entries.map(addInput), options: optionsOf(submission, group), onDuplicate: group.onDuplicate });
      added.push(...result.jobs);
    } catch (error: unknown) {
      throw new AddFailure(error, added, group.entries);
    }
  }
  if (!submission.isPaused || added.length === 0) {
    return added;
  }
  const paused = await api.jobPause({ ids: added.map((job) => job.id) });
  return paused.jobs;
}
