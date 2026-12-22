import { fireEvent, screen, within } from "@solidjs/testing-library";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { JobListParams } from "../engine/rpc.gen";
import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";
import { SEARCH_DEBOUNCE_MS } from "./search";
import { JobTable } from "./table";

const field = () => screen.getByRole("searchbox", { name: "Search downloads" }) as HTMLInputElement;
const grid = () => screen.queryByRole("grid", { name: "Downloads" });
const title = () => document.querySelector(".job-list-title")?.textContent ?? "";
const announcement = () => document.querySelector(".search-announcement")?.textContent ?? "";
const rowNames = () => within(grid() ?? document.createElement("div")).queryAllByRole("row").slice(1).map((row) => row.querySelector(".file-name")?.textContent ?? "");

/** The pause passes, the engine answers, and the list redraws on its beat (FEATURES §5 "Live updates"). */
async function answered() {
  await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
  await settleReads();
  await vi.advanceTimersByTimeAsync(250);
}

/** The search scenario, its `job.list` reads recorded, and any read past a cursor held until the test lets it through. */
async function recordedSearch() {
  const { engine } = await mountMainWindow(SCENARIOS.search);
  const reads: JobListParams[] = [];
  const real = engine.jobList;
  const gate = { release: () => {}, isHeld: false };
  engine.jobList = async (params) => {
    reads.push({ ...params });
    if (gate.isHeld && params?.cursor !== undefined) {
      await new Promise<void>((resolve) => (gate.release = resolve));
    }
    return real(params);
  };
  return { engine, reads, gate, list: real };
}

afterEach(() => void vi.restoreAllMocks());

describe("searching a history of many pages", () => {
  it("shows the first page while the next is read, and marks the list busy until the last", async () => {
    const { reads, gate } = await recordedSearch();
    gate.isHeld = true;

    await person().type(field(), "report");
    await answered();

    expect(reads).toHaveLength(2);
    expect(title()).toMatch(/1,000 of [\d,]+, still reading/);
    expect(grid()?.getAttribute("aria-busy")).toBe("true");
    expect(document.querySelector(".jobs-column")?.hasAttribute("aria-busy")).toBe(false);
    expect(announcement()).toBe("");
    gate.release();
    await answered();

    expect(title()).toMatch(/1,203 of [\d,]+FilterAdd$/);
    expect(grid()?.getAttribute("aria-busy")).toBe("false");
    expect(announcement()).toBe("1,203 results");
  });
});

describe("searching while jobs change", () => {
  it("reads only the jobs added since for a new job, and lists it", async () => {
    const { engine, reads } = await recordedSearch();
    await person().type(field(), "report");
    await answered();
    reads.length = 0;

    const { jobs } = await engine.jobAdd({ inputs: [{ input: "https://example.com/report-extra.pdf" }] });
    await answered();

    expect(reads[0]).toEqual({ query: "report", limit: 1000, addedSince: jobs[0]?.createdAt });
    expect(reads.every((read) => read.addedSince === jobs[0]?.createdAt)).toBe(true);
    expect(title()).toMatch(/1,204 of/);
  });

  it("reads nothing for a job that changes state or progresses", async () => {
    const { engine, reads, list } = await recordedSearch();
    await person().type(field(), "report");
    await answered();
    reads.length = 0;

    const { jobs } = await list({ query: "live-report-alpha" });
    await engine.jobPause({ ids: [jobs[0]?.id ?? ""] });
    await answered();
    await vi.advanceTimersByTimeAsync(5_000);

    expect(reads).toEqual([]);
  });

  it("reads the second of a renamed job, and lists it once it matches", async () => {
    const { engine, reads, list } = await recordedSearch();
    await person().type(field(), "report");
    await answered();
    reads.length = 0;

    const { jobs } = await list({ query: "holiday" });
    const [holiday] = jobs;
    await engine.jobUpdate({ id: holiday?.id ?? "", name: "report-holiday.zip" });
    await answered();

    expect(reads).toEqual([{ query: "report", limit: 1000, addedSince: holiday?.createdAt, addedBefore: (holiday?.createdAt ?? 0) + 1 }]);
    expect(title()).toMatch(/1,204 of/);
  });

  it("asks the table again only when the answer changes, and not while it waits to read", async () => {
    const { engine } = await recordedSearch();
    await person().type(field(), "report");
    await answered();
    const setMatches = vi.spyOn(JobTable.prototype, "setMatches");

    await engine.jobAdd({ inputs: [{ input: "https://example.com/another.iso" }] });
    expect(setMatches).not.toHaveBeenCalled();
    await answered();

    expect(setMatches).toHaveBeenCalled();
  });

  it("leaves a selected job that stopped matching out of the count, and lists it while selected", async () => {
    const { engine, list } = await recordedSearch();
    await person().type(field(), "report-holiday");
    await answered();
    const { jobs } = await list({ query: "holiday" });
    const id = jobs[0]?.id ?? "";
    await engine.jobUpdate({ id, name: "report-holiday.zip" });
    await answered();
    expect(rowNames()).toEqual(["report-holiday.zip"]);
    fireEvent.mouseDown(within(grid() as HTMLElement).getAllByRole("row")[1] as HTMLElement);

    await engine.jobUpdate({ id, name: "photos.zip" });
    await answered();

    expect(rowNames()).toEqual(["photos.zip"]);
    expect(title()).toMatch(/0 of/);
  });

  it("announces how many were found, and that none were", async () => {
    await recordedSearch();
    const user = person();
    await user.type(field(), "live-report");
    await answered();
    expect(announcement()).toBe("3 results");

    await user.type(field(), "-nothing");
    await answered();

    expect(announcement()).toBe("No results");
  });
});
