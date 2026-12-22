// The downloads of the categories scenario: ones the rules sorted, one chosen
// by hand, a finished one, and a person's category with a folder of its own.

import { build, type SampleJobs, type Seed } from "./jobs";

const MB = 1_000_000;

export const CHOSEN_BY_HAND = "chosen-by-hand.mkv";
export const FINISHED = "finished-report.pdf";

/** The category a person made in this scenario, matched before the built-in ones. */
export const ANIME = { id: "anime", name: "Anime", extensions: ["mkv"], folder: "/Volumes/Media/Anime" };

/** A category the settings still list but the engine no longer knows, so choosing it is refused. */
export const RETIRED = { id: "retired", name: "Retired", extensions: [] };

function seeds(now: number): Seed[] {
  const paused = { state: "paused" as const, pausedReason: "user" as const, totalBytes: 200 * MB, completedBytes: 40 * MB };
  return [
    { ...paused, name: "season-one.mkv", category: "anime" },
    { ...paused, name: "holiday-photos.zip" },
    { ...paused, name: CHOSEN_BY_HAND, category: "documents", isCategoryChosen: true },
    { name: FINISHED, state: "complete", totalBytes: 3 * MB, completedBytes: 3 * MB, completedAt: now - 600, directory: "/Users/preview/Downloads/Documents" },
  ];
}

export function categoryFieldJobs(now: number): SampleJobs {
  return { jobs: build(seeds(now), now), retrying: [], held: [] };
}
