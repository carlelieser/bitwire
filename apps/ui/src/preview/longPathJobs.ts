// The long-paths scenario (P-40): a category of the person's whose folder is
// longer than a job's may be, a finished download that category sorting left
// in the download folder for it, and a folder too long to type by hand.

import type { SettingsView } from "../engine/rpc.gen";
import { MAX_DIRECTORY_BYTES } from "./fakePaths";
import { build, type SampleJobs } from "./jobs";
import { withCategoryFolders } from "./settings";

const MB = 1_000_000;

const DEEP_FOLDER = `/Volumes/Archive/${"nested/".repeat(Math.ceil(MAX_DIRECTORY_BYTES / "nested/".length))}deep`;

/** The person's category, for `.deep` files, whose folder is past the bound. */
export const DEEP = { id: "deep", name: "Deep archives", extensions: ["deep"], folder: DEEP_FOLDER };

/** A folder within the bound that a file's name takes past it: paste it into the add dialog's Folder field. */
export const NEARLY_TOO_LONG = `/Users/preview/${"d".repeat(MAX_DIRECTORY_BYTES - "/Users/preview/".length - 4)}`;

export function withDeepCategory(): SettingsView {
  const settings = withCategoryFolders();
  return { ...settings, "categories.user": [...settings["categories.user"], DEEP] };
}

export function longPathJobs(now: number): SampleJobs {
  const kept = { name: "kept-backup.deep", state: "complete" as const, totalBytes: 8 * MB, completedBytes: 8 * MB, completedAt: now - 300 };
  const seeds = [{ ...kept, category: DEEP.id, directory: "/Users/preview/Downloads", folderKept: { reason: "tooLong" as const, category: DEEP.id } }];
  return { jobs: build(seeds, now), retrying: [], held: [] };
}
