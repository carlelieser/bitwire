// The downloads of the search scenario: a history long enough that a query
// reads more than one page, names that need folding, and a query that
// answers slowly.

import { type SampleJobs, build, type Seed } from "./jobs";
import { QUEUE_WORK } from "./queues";

const MB = 1_000_000;
const GB = 1_000 * MB;

/** Reports of the quarter, as many as it takes for a search for "report" to read two pages. */
export const REPORTS = 1_200;

/** A query with this word answers after `SLOW_SEARCH_MS`. */
export const SLOW_WORD = "slow";

/** How long a slow search takes to answer. */
export const SLOW_SEARCH_MS = 4_000;

const STATES = ["complete", "complete", "failed", "paused", "queued"] as const;

function reports(): Seed[] {
  return Array.from({ length: REPORTS }, (_, index) => {
    const state = STATES[index % STATES.length] ?? "complete";
    const name = `quarterly-report-${String(index + 1).padStart(4, "0")}.pdf`;
    return { name, state, totalBytes: 2 * MB, completedBytes: state === "complete" ? 2 * MB : MB / 2, ...(state === "queued" ? { queue: QUEUE_WORK } : {}) };
  });
}

/** Running downloads that match "report" too, so rows are seen to update where they stand. */
function liveReports(): Seed[] {
  return ["live-report-alpha.zip", "live-report-beta.zip", "live-report-gamma.zip"].map((name) => ({
    name,
    state: "active",
    totalBytes: 6 * GB,
    completedBytes: GB,
    hasRanges: true,
    targetConnections: 4,
  }));
}

/** Names a search folds: accents, `ß`, strokes, a host written in Unicode, and scripts written without spaces. */
function foldedNames(): Seed[] {
  const done = { state: "complete", totalBytes: 12 * MB, completedBytes: 12 * MB } as const;
  return [
    { ...done, name: "Café Menü Résumé.pdf" },
    { ...done, name: "Straße Übersicht.pdf" },
    { ...done, name: "Łódź photos 2026.zip" },
    { ...done, name: "Ørsted handbook.pdf" },
    { ...done, name: "katalog.pdf", input: "https://bücher.example/katalog.pdf" },
    { ...done, name: "東京タワー動画.mp4" },
    { ...done, name: "東京動画.mp4" },
    { ...done, name: "大阪城の写真.zip" },
    { ...done, name: "ภาพถ่ายกรุงเทพ.zip" },
  ];
}

function otherNames(): Seed[] {
  return [
    { name: "slow-answer-notes.txt", state: "complete", totalBytes: MB, completedBytes: MB },
    { name: "ubuntu-26.04-desktop-amd64.iso", state: "paused", pausedReason: "user", totalBytes: 6 * GB, completedBytes: 2 * GB },
    { name: "holiday-photos.zip", state: "waiting", totalBytes: GB, completedBytes: GB / 3 },
  ];
}

export function searchJobs(now: number): SampleJobs {
  const jobs = build([...foldedNames(), ...otherNames(), ...liveReports(), ...reports()], now);
  return { jobs, retrying: [], held: [], slowSearch: SLOW_WORD };
}
