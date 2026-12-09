// The add dialog's state, apart from the screen (FEATURES §5 "Add dialog").

import type { EngineApi, JobView, ProbeResult } from "../engine/rpc.gen";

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

export interface Entry {
  input: string;
  status: Status;
  isChecked: boolean;
}

export function checking(input: string): Entry {
  return { input, status: { kind: "checking" }, isChecked: true };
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

/** The engine's message without the code the transport puts in front of it. */
export function reason(error: unknown): string {
  const text = typeof error === "string" ? error : error instanceof Error ? error.message : "";
  const message = text.replace(/^engine error -?\d+:\s*/, "").trim();
  return message.length > 0 ? message.charAt(0).toUpperCase() + message.slice(1) : "The engine gave no reason.";
}

export function isAbsoluteFolder(folder: string): boolean {
  return ABSOLUTE_PATH.test(folder.trim());
}

export interface Submission {
  inputs: string[];
  /** Blank uses the folder resolution decides. */
  folder: string;
  isPaused: boolean;
}

/** Adds the jobs, pausing them first when asked; returns them as added. */
export async function submit(api: EngineApi, submission: Submission): Promise<JobView[]> {
  const folder = submission.folder.trim();
  const added = await api.jobAdd({ inputs: submission.inputs, options: folder === "" ? {} : { directory: folder } });
  if (!submission.isPaused) {
    return added.jobs;
  }
  const paused = await api.jobPause({ ids: added.jobs.map((job) => job.id) });
  return paused.jobs;
}
