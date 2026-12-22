import { fireEvent, screen, within } from "@solidjs/testing-library";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { JobListParams } from "../engine/rpc.gen";
import { SCENARIOS } from "../preview/scenario";
import { job } from "../sidebar/fixtures";
import { mountMainWindow } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";
import { EVENT_PAUSE_MS } from "./listEvents";
import { SEARCH_DEBOUNCE_MS } from "./searchQuery";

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

/** Whether a read only checks named jobs or counts, as against reading a page of the list. */
const isCheck = (read: JobListParams) => read.ids !== undefined || read.limit === 1;

describe("searching a history of many pages", () => {
  it("shows the count of every match from the first answer, while the later pages are still to read", async () => {
    const { reads, gate } = await recordedSearch();
    gate.isHeld = true;

    await person().type(field(), "report");
    await answered();

    expect(reads[0]).toEqual({ query: "report", sort: { by: "added", direction: "descending" }, limit: 100 });
    expect(title()).toMatch(/^All· 1,203 of 7,215FilterAdd$/);
    expect(announcement()).toBe("1,203 results");
    expect(grid()?.getAttribute("aria-rowcount")).toBe("1204");
    gate.release();
    await answered();

    expect(title()).toMatch(/^All· 1,203 of 7,215FilterAdd$/);
  });
});

describe("searching while jobs change", () => {
  it("checks a new job by its id against the query, and lists and counts it", async () => {
    const { engine, reads } = await recordedSearch();
    await person().type(field(), "report");
    await answered();
    reads.length = 0;

    const { jobs } = await engine.jobAdd({ inputs: [{ input: "https://example.com/report-extra.pdf" }] });
    await answered();

    expect(reads.some((read) => read.query === "report" && read.ids?.includes(jobs[0]?.id ?? "") === true)).toBe(true);
    expect(reads.every(isCheck)).toBe(true);
    expect(title()).toMatch(/1,204 of/);
  });

  it("checks a job that changes state by its id, and reads no page of the list", async () => {
    const { engine, reads, list } = await recordedSearch();
    await person().type(field(), "report");
    await answered();
    reads.length = 0;

    const { jobs } = await list({ query: "live-report-alpha" });
    await engine.jobPause({ ids: [jobs[0]?.id ?? ""] });
    await answered();
    await vi.advanceTimersByTimeAsync(5_000);

    expect(reads.length).toBeGreaterThan(0);
    expect(reads.every(isCheck)).toBe(true);
  });

  it("checks a renamed job by its id, and lists it once it matches", async () => {
    const { engine, reads, list } = await recordedSearch();
    await person().type(field(), "report");
    await answered();
    reads.length = 0;

    const { jobs } = await list({ query: "holiday" });
    const [holiday] = jobs;
    await engine.jobUpdate({ id: holiday?.id ?? "", name: "report-holiday.zip" });
    await answered();

    expect(reads.some((read) => read.ids?.includes(holiday?.id ?? "") === true)).toBe(true);
    expect(reads.every(isCheck)).toBe(true);
    expect(title()).toMatch(/1,204 of/);
  });

  it("leaves a selected job that stopped matching out of the count, and lists it while selected, announcing the count only when the answer was read", async () => {
    const { engine, list } = await recordedSearch();
    await person().type(field(), "report-holiday");
    await answered();
    const heard = announcement();
    const { jobs } = await list({ query: "holiday" });
    const id = jobs[0]?.id ?? "";
    await engine.jobUpdate({ id, name: "report-holiday.zip" });
    await answered();
    expect(rowNames()).toEqual(["report-holiday.zip"]);
    expect(announcement()).toBe(heard);
    fireEvent.mouseDown(within(grid() as HTMLElement).getAllByRole("row")[1] as HTMLElement);

    await engine.jobUpdate({ id, name: "photos.zip" });
    await answered();

    expect(rowNames()).toEqual(["photos.zip"]);
    expect(title()).toMatch(/0 of/);
    /** The count changed twice since the answer was read; it was announced once, then. */
    expect(announcement()).toBe(heard);
    expect(heard).toBe("No results");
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

  it("counts a job added to the view beside the matches of a search it does not match", async () => {
    const jobs = Array.from({ length: 100 }, (_, at) => job(`j${at + 1}`, { createdAt: at + 1, name: at < 3 ? `ubuntu-${at}.iso` : `other-${at}.iso` }));
    const { engine } = await mountMainWindow({ ...SCENARIOS.empty, jobs: () => ({ jobs, retrying: [], held: [] }) });
    await person().type(field(), "ubuntu");
    await answered();
    expect(title()).toMatch(/· 3 of 100Filter/);

    await engine.jobAdd({ inputs: [{ input: "https://example.com/debian.iso" }] });
    await vi.advanceTimersByTimeAsync(EVENT_PAUSE_MS);
    await answered();

    expect(title()).toMatch(/· 3 of 101Filter/);
  });

  it("reads the view's count again for a check of what events touched, not for progress", async () => {
    const jobs = Array.from({ length: 100 }, (_, at) => job(`j${at + 1}`, { createdAt: at + 1, name: at < 3 ? `ubuntu-${at}.iso` : `other-${at}.iso`, state: "active" }));
    const { engine } = await mountMainWindow({ ...SCENARIOS.empty, jobs: () => ({ jobs, retrying: [], held: [] }) });
    await person().type(field(), "ubuntu");
    await answered();
    const counts: JobListParams[] = [];
    const real = engine.jobList;
    engine.jobList = async (params) => (params?.limit === 1 && params.query === undefined ? counts.push({ ...params }) : 0, real(params));

    for (let beat = 1; beat <= 8; beat += 1) {
      engine.bus.emit("job.progress", { jobs: [{ id: "j50", completedBytes: beat, totalBytes: 100, bytesPerSecond: 1, connections: 1 }] });
      await answered();
    }
    expect(counts).toEqual([]);
    await engine.jobAdd({ inputs: [{ input: "https://example.com/debian.iso" }] });
    await vi.advanceTimersByTimeAsync(EVENT_PAUSE_MS);
    await answered();

    expect(counts).toHaveLength(1);
  });
});
