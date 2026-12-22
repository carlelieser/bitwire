// The downloads of the file-conflicts scenario: what each conflict policy
// leaves on the list, and the finished files a clash can be made with.

import type { JobErrorView } from "../engine/rpc.gen";
import { build, type SampleJobs, type Seed } from "./jobs";

const MB = 1_000_000;

export const CONFLICT_NAMES = {
  held: "report.pdf",
  replaced: "photo.png",
  replacing: "annual-report.pdf",
  stopped: "budget.xlsx",
  freed: "appeared-while-fetching.zip",
  folder: "folder-in-the-way.zip",
} as const;

function failed(name: string, error: JobErrorView, conflict: "skip" | "fail"): Seed {
  return { name, input: `https://downloads.example.com/again/${name}`, state: "failed", totalBytes: 40 * MB, completedBytes: 10 * MB, conflict, error };
}

function seeds(now: number): Seed[] {
  const done = { state: "complete", totalBytes: 2 * MB, completedBytes: 2 * MB, completedAt: now - 600 } as const;
  return [
    failed(CONFLICT_NAMES.held, { kind: "file_exists", message: "a file has this name", detail: "conflict_skip" }, "skip"),
    failed(CONFLICT_NAMES.stopped, { kind: "file_exists", message: "a file has this name", detail: "conflict_fail" }, "fail"),
    failed(CONFLICT_NAMES.freed, { kind: "file_exists", message: "a file has this name" }, "fail"),
    failed(CONFLICT_NAMES.folder, { kind: "file_exists", message: "a folder has this name", detail: "folder_in_the_way" }, "fail"),
    { ...done, name: CONFLICT_NAMES.held, mime: "application/pdf" },
    { ...done, name: CONFLICT_NAMES.stopped, mime: "application/vnd.ms-excel" },
    { name: CONFLICT_NAMES.replacing, input: "https://downloads.example.com/again/annual-report.pdf", state: "active", totalBytes: 40 * MB, completedBytes: 12 * MB, conflict: "overwrite" },
    { ...done, name: CONFLICT_NAMES.replaced, mime: "image/png", fileReplaced: true },
  ];
}

export function conflictJobs(now: number): SampleJobs {
  return { jobs: build(seeds(now), now), retrying: [], held: [] };
}
