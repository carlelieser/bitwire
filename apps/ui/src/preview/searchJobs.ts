// The downloads of the search scenarios: a history long enough that a query
// reads more than one page, a larger one whose pages are seen arriving, names
// that need folding, a query that answers slowly, and downloads that change
// state all the time, and downloads whose size is not known.

import { type SampleJobs, build, type Seed } from "./jobs";
import { QUEUE_WORK } from "./queues";

const MB = 1_000_000;
const GB = 1_000 * MB;

/** Reports of the quarter, as many as it takes for a search for "report" to read two pages. */
export const REPORTS = 1_200;

/** Archives, as many as it takes for a search for "archive" to read six pages. */
export const ARCHIVES = 6_000;

/** A query with this word takes `PAGE_READ_MS` to read each page, so the pages are seen arriving. */
export const PAGED_WORD = "archive";

/** How long a page of a paged search takes to read. */
export const PAGE_READ_MS = 700;

/** Downloads of the busy variant that flip between running and paused on every tick of the engine. */
export const BUSY_NAMES = ["busy-flip-1.bin", "busy-flip-2.bin", "busy-flip-3.bin", "busy-flip-4.bin"] as const;

/** How often the busy variant's engine ticks: faster than the pause a search waits for. */
export const BUSY_TICK_MS = 100;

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

function archives(): Seed[] {
  return Array.from({ length: ARCHIVES }, (_, index) => ({ name: `bulk-archive-${String(index + 1).padStart(4, "0")}.tar`, state: "complete", totalBytes: 700 * MB, completedBytes: 700 * MB }));
}

function busyDownloads(): Seed[] {
  return BUSY_NAMES.map((name) => ({ name, state: "active", totalBytes: 40 * GB, completedBytes: GB, hasRanges: true, targetConnections: 4 }));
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

/** Downloads the engine does not know the size of: a size filter leaves them out. */
export const UNKNOWN_SIZE_NAMES = ["live-capture.ts", "stream-dump.ts", "mirror-index.html"] as const;

function unknownSizes(): Seed[] {
  return UNKNOWN_SIZE_NAMES.map((name) => ({ name, state: "active", completedBytes: 3 * MB }));
}

function searchSet(now: number, extra: readonly Seed[]): SampleJobs {
  const jobs = build([...foldedNames(), ...otherNames(), ...liveReports(), ...extra, ...reports(), ...archives()], now);
  const flipping = jobs.filter((entry) => BUSY_NAMES.some((name) => name === entry.name)).map((entry) => entry.id);
  return { jobs, retrying: [], held: [], slowSearch: SLOW_WORD, pagedSearch: PAGED_WORD, flipping };
}

export function searchJobs(now: number): SampleJobs {
  return searchSet(now, []);
}

/** The search scenario with downloads whose state changes on every tick, as a busy engine's do. */
export function busySearchJobs(now: number): SampleJobs {
  return searchSet(now, busyDownloads());
}

/** The busy variant with downloads of unknown size too, for the Filter popover. */
export function filterSearchJobs(now: number): SampleJobs {
  return searchSet(now, [...busyDownloads(), ...unknownSizes()]);
}
