// Frame timing of a scrolling job list, measured in the browser the preview
// runs in with its own `requestAnimationFrame` clock (SPEC NFR-P7).

/** SPEC NFR-P7: p99 of the frame times, and the longest any frame may take. */
export const P99_BUDGET_MS = 16.7;
export const LONGEST_FRAME_MS = 50;
/** How long the idle page is watched to learn the display's refresh interval. */
const REFRESH_PROBE_SECONDS = 1;

export interface FrameReport {
  /** The display's interval between frames, such as 8.3 ms at 120 Hz. */
  refreshMs: number;
  frames: number;
  p99Ms: number;
  maxMs: number;
  /** Frames that took more refresh intervals than the p99 budget allows. */
  overBudget: number;
  /** Frames that took longer than the longest frame allowed. */
  overLimit: number;
  /** Whether the run meets NFR-P7. */
  isWithinBudget: boolean;
}

export function median(values: readonly number[]): number {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.floor(sorted.length / 2)] ?? 0;
}

/**
 * A frame is shown on a refresh, so its time is a whole number of refresh
 * intervals; the milliseconds around that are the timer's jitter. Counting
 * intervals keeps 17.1 ms on a 120 Hz display (two intervals, as 16.7 ms
 * is) from counting as a missed frame.
 */
export function intervals(frameMs: number, refreshMs: number): number {
  return Math.max(1, Math.round(frameMs / refreshMs));
}

/** The p99 by nearest rank, so it is a frame that happened. */
export function summarize(frameMs: readonly number[], refreshMs: number): FrameReport {
  const shown = frameMs.map((ms) => intervals(ms, refreshMs)).sort((a, b) => a - b);
  const budget = intervals(P99_BUDGET_MS, refreshMs);
  const p99 = shown[Math.max(1, Math.ceil(shown.length * 0.99)) - 1] ?? 0;
  const overLimit = shown.filter((count) => count * refreshMs > LONGEST_FRAME_MS).length;
  return {
    refreshMs,
    frames: shown.length,
    p99Ms: p99 * refreshMs,
    maxMs: (shown.at(-1) ?? 0) * refreshMs,
    overBudget: shown.filter((count) => count > budget).length,
    overLimit,
    isWithinBudget: shown.length > 0 && p99 <= budget && overLimit === 0,
  };
}

export interface ScrollRun {
  seconds: number;
  /** Zero measures the frames of the idle page. */
  pixelsPerSecond: number;
}

/** Where a back-and-forth sweep over `range` pixels is after `distance` pixels of travel. */
export function sweep(distance: number, range: number): number {
  const position = distance % (2 * range);
  return position <= range ? position : 2 * range - position;
}

/** The time between each animation frame of a run that moves `viewport` as `run` says. */
function watchFrames(viewport: HTMLElement, run: ScrollRun): Promise<number[]> {
  const range = Math.max(1, viewport.scrollHeight - viewport.clientHeight);
  const frameMs: number[] = [];
  return new Promise((resolve) => {
    let started: number | undefined;
    let previous = 0;
    const onFrame = (now: number) => {
      if (started === undefined) {
        started = now;
      } else {
        frameMs.push(now - previous);
        viewport.scrollTop = sweep(((now - started) / 1000) * run.pixelsPerSecond, range);
      }
      previous = now;
      if (now - (started ?? now) < run.seconds * 1000) {
        requestAnimationFrame(onFrame);
      } else {
        resolve(frameMs);
      }
    };
    requestAnimationFrame(onFrame);
  });
}

/** Watches the idle page for the display's refresh interval, then scrolls `viewport` down and up and reports the frame times. */
export async function measureScroll(viewport: HTMLElement, run: ScrollRun): Promise<FrameReport> {
  const idle = await watchFrames(viewport, { seconds: REFRESH_PROBE_SECONDS, pixelsPerSecond: 0 });
  return summarize(await watchFrames(viewport, run), median(idle));
}
