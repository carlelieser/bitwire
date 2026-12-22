// Select-all and End where the list has rows it no longer matches: selected
// jobs a filter hides stay on top, marked and not counted, and the keys go
// past them to the end of the jobs that match (FEATURES §5 "Selection and
// keyboard").

import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { SCENARIOS } from "../preview/scenario";
import { job } from "../sidebar/fixtures";
import { mountMainWindow, redrawn } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";

const grid = () => screen.getByRole("grid", { name: "Downloads" });
const selected = () => within(grid()).queryAllByRole("row", { selected: true });

/** 8,000 jobs, j8000 the newest; five in eight are paused. */
function eightThousand(): JobView[] {
  return Array.from({ length: 8_000 }, (_, at) => job(`j${at + 1}`, { createdAt: at + 1, state: at % 8 < 5 ? "paused" : "queued" }));
}

/** Reads answer and the list draws what came, as often as reading through 8,000 jobs needs. */
async function readThrough() {
  for (let read = 0; read < 30; read += 1) {
    await settleReads();
  }
  await redrawn();
}

describe("select-all and End past the rows a filter no longer matches", () => {
  it("selects every matching job and goes to the last, the marked rows on top not counted against them", async () => {
    const jobs = eightThousand();
    await mountMainWindow({ ...SCENARIOS.empty, jobs: () => ({ jobs, retrying: [], held: [] }) });
    const user = person();
    grid().focus();
    await user.keyboard("{Control>}a{/Control}");
    await readThrough();

    await user.click(screen.getByRole("button", { name: /^Filter/ }));
    await user.click(screen.getByRole("checkbox", { name: "Paused" }));
    await readThrough();
    await user.keyboard("{Escape}");
    grid().focus();
    await user.keyboard("{Control>}a{/Control}");
    await readThrough();

    expect(grid().getAttribute("aria-rowcount")).toBe("8001");
    expect(screen.getByRole("heading", { name: "8000 selected" })).toBeDefined();
    await user.keyboard("{End}");
    await readThrough();
    const last = selected();
    expect(last.map((row) => row.id)).toEqual(["job-j1"]);
    /** Deselected, the marked rows leave: the last job is the last of the 5,000 paused ones. */
    expect(last[0]?.getAttribute("aria-rowindex")).toBe(grid().getAttribute("aria-rowcount"));
    expect(grid().getAttribute("aria-rowcount")).toBe("5001");
  });
});
