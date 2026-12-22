// The engine goes away mid-session and comes back: the window keeps its rows,
// dimmed, then builds the list again, read from the top, and opens it at the
// job that was at the top of the view (FEATURES §5 "Reading the list").

import { fireEvent, screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import type { JobListParams } from "../engine/rpc.gen";
import { RECONNECT_DELAYS_MS } from "../engine/reconnect";
import { MANY_JOBS } from "../preview/manyJobs";
import { SCENARIOS } from "../preview/scenario";
import { ROW_HEIGHTS } from "../settings/client";
import { mountMainWindow, redrawn } from "../testing/mainWindow";
import { settleReads } from "../testing/user";

const DROP_AFTER_MS = 3_000;
const grid = () => screen.getByRole("grid", { name: "Downloads" });
const viewport = () => document.querySelector(".job-viewport") as HTMLDivElement;
const rowAt = (index: number) => grid().querySelector(`[aria-rowindex="${index + 2}"]`);

/** Reads answer and the list draws what came, as often as reading through every job needs. */
async function readThrough() {
  for (let page = 0; page <= MANY_JOBS / 1000 + 1; page += 1) {
    await settleReads();
  }
  await redrawn();
}

/** The many-jobs scenario, its engine gone after 3 s and back at the second reconnect; its `job.list` calls recorded. */
async function returning() {
  const mounted = await mountMainWindow({ ...SCENARIOS["many-jobs"], connection: { kind: "drops", afterMs: DROP_AFTER_MS, recoversOn: 2 } });
  const reads: JobListParams[] = [];
  const real = mounted.engine.jobList;
  mounted.engine.jobList = async (params) => (reads.push({ ...params }), real(params));
  return { ...mounted, reads };
}

describe("the engine's return mid-session", () => {
  it("builds the list again from the top and opens it at the job that was at the top of the view", async () => {
    const { engine, reads } = await returning();
    const above = (await engine.jobList({ fields: "ids", limit: 11 })).ids?.[10] ?? "";
    viewport().scrollTop = 3_000 * ROW_HEIGHTS.comfortable;
    fireEvent.scroll(viewport());
    await readThrough();
    const top = rowAt(3_000)?.id.replace(/^job-/, "") ?? "";
    const before = grid();

    await vi.advanceTimersByTimeAsync(DROP_AFTER_MS);
    expect(grid().hasAttribute("data-dimmed")).toBe(true);
    await engine.jobRemove({ ids: [above], deleteData: false });
    reads.length = 0;
    await vi.advanceTimersByTimeAsync((RECONNECT_DELAYS_MS[0] ?? 0) + (RECONNECT_DELAYS_MS[1] ?? 0));
    await readThrough();

    expect(grid()).not.toBe(before);
    expect(grid().hasAttribute("data-dimmed")).toBe(false);
    expect(reads[0]?.cursor).toBeUndefined();
    expect(grid().getAttribute("aria-rowcount")).toBe(String(MANY_JOBS));
    expect(rowAt(2_999)?.id).toBe(`job-${top}`);
    expect(viewport().scrollTop).toBe(2_999 * ROW_HEIGHTS.comfortable);
  });
});
