// The fake engine's `job.previewNames`: the rule `job.add` applies to a name,
// over the fake's jobs. A finished download stands for a file of its name, an
// unfinished one holds its name, and `Documents` is a folder.

import type { ConflictPolicy, JobPreviewNamesParams, JobView, PreviewInput, PreviewNamesResult, RowPreview } from "../engine/rpc.gen";
import { pathRefusal, type Placed, rpcErrorOf } from "./fakePaths";
import { refused } from "./refusals";

const FOLDERS: ReadonlySet<string> = new Set(["Documents"]);

/** `name (1).ext`, as the engine numbers a name: before the first dot that does not start it (api/name-cases.json). */
function numbered(name: string, attempt: number): string {
  const dot = name.indexOf(".", 1);
  return dot < 0 ? `${name} (${attempt})` : `${name.slice(0, dot)} (${attempt})${name.slice(dot)}`;
}

/** What the fake reads of a job: its folder, its name, and whether it is finished. */
export type NamedJob = Pick<JobView, "directory" | "name" | "state">;

/** Refuses `overwrite` for a row without its own name, where the `overwrite` is, as the engine does. */
function checkOverwrite(row: PreviewInput, index: number, shared: ConflictPolicy | undefined): void {
  if ((row.conflict ?? shared) === "overwrite" && row.name === undefined) {
    const path = row.conflict === undefined ? "options.conflict" : `inputs[${index}].conflict`;
    throw refused({ kind: "invalid_input", field: "conflict", path }, "overwrite needs the file's name, so the file it replaces is known");
  }
}

/** What the folder holds and what the jobs in it hold. */
class Names {
  private readonly files: ReadonlySet<string>;
  private readonly held: Set<string>;

  constructor(jobs: readonly NamedJob[], directory: string | undefined) {
    const here = jobs.filter((job) => job.directory === directory);
    this.files = new Set(here.filter((job) => job.state === "complete").map((job) => job.name));
    this.held = new Set(here.filter((job) => job.state !== "complete").map((job) => job.name));
  }

  hasFile(name: string): boolean {
    return this.files.has(name) || FOLDERS.has(name);
  }

  isFolder(name: string): boolean {
    return FOLDERS.has(name);
  }

  /** The first of `name`, `name (1).ext`, ... that no job holds, nor a file under `rename`; the name then stays held. */
  settle(name: string, policy: ConflictPolicy): string {
    const isTaken = (candidate: string, isFileCounted: boolean) => this.held.has(candidate) || (isFileCounted && this.hasFile(candidate));
    let free = name;
    for (let attempt = 1; isTaken(free, policy === "rename" || free !== name); attempt += 1) {
      free = numbered(name, attempt);
    }
    this.held.add(free);
    return free;
  }
}

function outcome(names: Names, name: string, free: string, policy: ConflictPolicy): RowPreview {
  if (free !== name) {
    return { kind: "save_as", name: free, numbered: true };
  }
  if (policy === "rename" || !names.hasFile(name)) {
    return { kind: "save_as", name, numbered: false };
  }
  if (policy !== "overwrite") {
    return { kind: "will_fail", policy };
  }
  return names.isFolder(name) ? { kind: "folder_in_the_way" } : { kind: "replace", name };
}

function preview(names: Names, row: PreviewInput, shared: ConflictPolicy): RowPreview {
  const given = (row.name ?? row.suggestedName ?? "").trim();
  if (given === "") {
    return row.name === undefined ? { kind: "unnamed" } : { kind: "invalid_name" };
  }
  if (/[\\/]/.test(given)) {
    return { kind: "invalid_name" };
  }
  const policy = row.conflict ?? shared;
  if (row.name !== undefined && policy === "skip" && names.hasFile(given)) {
    return { kind: "left_out" };
  }
  return outcome(names, given, names.settle(given, policy), policy);
}

/** What the fake engine decides for a preview: the policy setting as it is now, and where each row goes, no folder for the download folder. */
export interface PreviewRules {
  policy: ConflictPolicy;
  placeOf?: (row: PreviewInput) => Placed;
}

/** `job.previewNames`; a row without its own policy takes the shared one, else the setting; each row is judged in the folder it goes to, and one whose path the add would refuse carries that refusal. */
export function previewNames(jobs: readonly NamedJob[], params: JobPreviewNamesParams, rules: PreviewRules): PreviewNamesResult {
  const shared = params.options?.conflict;
  params.inputs.forEach((row, index) => checkOverwrite(row, index, shared));
  const folders = new Map<string | undefined, Names>();
  const namesIn = (folder: string | undefined): Names => {
    const names = folders.get(folder) ?? new Names(jobs, folder);
    folders.set(folder, names);
    return names;
  };
  const placeOf = rules.placeOf ?? ((): Placed => ({ folder: params.options?.directory }));
  const answer = (row: PreviewInput, index: number): RowPreview => {
    const refusal = pathRefusal(params.options?.directory, (row.name ?? row.suggestedName ?? "").trim(), index);
    if (refusal !== undefined) {
      return { kind: "refused", error: rpcErrorOf(refusal) };
    }
    const placed = placeOf(row);
    const named = preview(namesIn(placed.folder), row, shared ?? rules.policy);
    return placed.folderKept === undefined ? named : { ...named, folderKept: placed.folderKept };
  };
  return { names: params.inputs.map(answer) };
}
