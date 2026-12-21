// The add dialog's state, apart from the screen (FEATURES §5 "Add dialog").

import type { AddOptions, EngineApi, JobView, OnDuplicate, ProbeResult } from "../engine/rpc.gen";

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
  | { kind: "failed"; reason: string };

/** What to do with an input that is already a job. */
export type DuplicateChoice = Exclude<OnDuplicate, "error">;

export interface Entry {
  input: string;
  status: Status;
  isChecked: boolean;
  /** Set when a job already has this input. */
  duplicate?: { of: JobView; choice: DuplicateChoice };
}

export function checking(input: string, existing?: JobView): Entry {
  const entry: Entry = { input, status: { kind: "checking" }, isChecked: true };
  return existing === undefined ? entry : { ...entry, duplicate: { of: existing, choice: "skip" } };
}

/** The checked rows that add something; a skipped duplicate adds nothing. */
export function toAdd(entries: readonly Entry[]): Entry[] {
  return entries.filter((entry) => entry.isChecked && entry.duplicate?.choice !== "skip");
}

/** A failed probe unchecks its row (FEATURES §5 "Probe failed"). */
export function probed(entry: Entry, status: Status): Entry {
  return { ...entry, status, isChecked: status.kind === "failed" ? false : entry.isChecked };
}

/** The probe's name, else the URL's last path segment, else the input. */
export function displayName(entry: Entry): string {
  if (entry.status.kind === "ready" && entry.status.probe.suggestedName !== undefined) {
    return entry.status.probe.suggestedName;
  }
  const url = URL.parse(entry.input);
  const segment = url?.pathname.split("/").filter((part) => part.length > 0).pop();
  return segment === undefined ? entry.input : decodeURIComponent(segment);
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

/** A lowercase word ending where a word in a sentence ends; `tls.insecure_hosts`, a URL, or a path does not. */
const PLAIN_WORD = /^\p{Ll}[\p{L}'’-]*(?=\s|[,;!?]|[.:](?!\S)|$)/u;

/**
 * The engine's message without the code the transport puts in front of it.
 * A message that starts with a plain word starts with a capital; one that
 * starts with a setting key or other identifier keeps its exact spelling.
 */
export function reason(error: unknown): string {
  const text = typeof error === "string" ? error : error instanceof Error ? error.message : "";
  const message = text.replace(/^engine error -?\d+:\s*/, "").trim();
  if (message.length === 0) {
    return "The engine gave no reason.";
  }
  return PLAIN_WORD.test(message) ? message.charAt(0).toUpperCase() + message.slice(1) : message;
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

/**
 * Adds the jobs, one call per way of treating duplicates, pausing them first
 * when asked; returns them as added. An input that became a job since the
 * dialog looked is left out, like any other duplicate nobody chose to repeat.
 */
export async function submit(api: EngineApi, submission: Submission): Promise<JobView[]> {
  const folder = submission.folder.trim();
  const options: AddOptions = {
    ...(folder === "" ? {} : { directory: folder }),
    ...(submission.queue === undefined ? {} : { queue: submission.queue }),
  };
  const added: JobView[] = [];
  for (const onDuplicate of ["skip", "replace", "add"] as const) {
    const chosen = toAdd(submission.entries).filter((entry) => (entry.duplicate?.choice ?? "skip") === onDuplicate);
    if (chosen.length > 0) {
      const result = await api.jobAdd({ inputs: chosen.map((entry) => entry.input), options, onDuplicate });
      added.push(...result.jobs);
    }
  }
  if (!submission.isPaused || added.length === 0) {
    return added;
  }
  const paused = await api.jobPause({ ids: added.map((job) => job.id) });
  return paused.jobs;
}
