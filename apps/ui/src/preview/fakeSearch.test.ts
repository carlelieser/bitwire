import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { FakeEngine } from "./engine";
import { SCENARIOS } from "./scenario";
import type { EngineNotification } from "../engine/transport";
import { ARCHIVES, BUSY_NAMES, BUSY_TICK_MS, PAGE_READ_MS, REPORTS, SLOW_SEARCH_MS } from "./searchJobs";
import { folded, jobWords, searchWords } from "./searchWords";

const NOW = 1_800_000_000;

async function names(params: Parameters<FakeEngine["jobList"]>[0]): Promise<string[]> {
  const engine = new FakeEngine(SCENARIOS.all, NOW);
  return (await engine.jobList(params)).jobs.map((entry) => entry.name);
}

describe("job.list in the fake engine", () => {
  it("matches word prefixes of the name and URL in any case", async () => {
    const found = await names({ query: "UBUNTU desk" });

    expect(found).toContain("ubuntu-26.04-desktop-amd64.iso");
    expect(found.every((name) => name.includes("ubuntu"))).toBe(true);
  });

  it("matches nothing for a query without words or a word inside another", async () => {
    expect(await names({ query: " -- " })).toEqual([]);
    expect(await names({ query: "buntu" })).toEqual([]);
  });

  it("keeps the jobs in one of the states given", async () => {
    const engine = new FakeEngine(SCENARIOS.all, NOW);
    const listed = await engine.jobList({ states: ["failed", "complete"] });

    expect(listed.jobs.length).toBeGreaterThan(0);
    expect(listed.jobs.every((entry) => entry.state === "failed" || entry.state === "complete")).toBe(true);
  });

  it("keeps the jobs whose id starts with idPrefix, in either case, and refuses a malformed one", async () => {
    const engine = new FakeEngine(SCENARIOS.all, NOW);
    const first = (await engine.jobList({})).jobs[0];
    const prefix = first.id.slice(0, 4);

    const upper = await engine.jobList({ idPrefix: prefix.toUpperCase() });
    const lower = await engine.jobList({ idPrefix: prefix.toLowerCase() });

    expect(upper.jobs.map((entry) => entry.id)).toContain(first.id);
    expect(lower).toEqual(upper);
    expect((await engine.jobList({ idPrefix: "7ZZZ" })).jobs).toEqual([]);
    for (const idPrefix of ["012", "0".repeat(27), "0123U"]) {
      await expect(engine.jobList({ idPrefix })).rejects.toMatchObject({ data: { field: "idPrefix" } });
    }
  });
});

describe("search words in the fake engine", () => {
  it("fold case, accents, and compatibility forms as the engine does", () => {
    expect(searchWords("re\u0301sume\u0301")).toEqual(searchWords("RÉSUMÉ"));
    expect(searchWords("İstanbul ıstanbul")).toEqual(["istanbul"]);
    expect(searchWords("ΟΔΗΓΟΣ")).toEqual(searchWords("οδηγός"));
    expect(searchWords("Ⓐrchive ﬁle")).toEqual(["archive", "file"]);
    expect(searchWords("नमस्ते")).toEqual(["नमस्ते"]);
  });

  it("cut scripts without spaces into two-letter grams", () => {
    expect(searchWords("東京タワー")).toEqual(["タワ", "ワー", "ー", "京タ", "東京"].sort());
  });

  it("read a job's URL decoded", () => {
    expect(jobWords("menu.pdf", "https://example.com/Caf%C3%A9/m")).toContain("cafe");
  });
});

describe("job.list refusals in the fake engine", () => {
  it("refuses a query past either limit with the limit", async () => {
    const engine = new FakeEngine(SCENARIOS.all, NOW);
    const words = Array.from({ length: 17 }, (_, index) => `w${index}x`).join(" ");

    await expect(engine.jobList({ query: words })).rejects.toMatchObject({ data: { field: "query", queryLimit: { name: "tooManyWords", max: 16 } } });
    await expect(engine.jobList({ query: "a".repeat(1_025) })).rejects.toMatchObject({ data: { queryLimit: { name: "tooLong", maxBytes: 1_024 } } });
  });

  it("refuses states that name none, as the engine does", async () => {
    const engine = new FakeEngine(SCENARIOS.all, NOW);

    await expect(engine.jobList({ states: [] })).rejects.toMatchObject({ data: { kind: "invalid_params" } });
  });
});

describe("the search scenario", () => {
  /** One engine for the queries, which only read. */
  const search = new FakeEngine(SCENARIOS.search, NOW);
  const namesOf = async (query: string) => (await search.jobList({ query, limit: 1_000 })).jobs.map((entry) => entry.name);

  it("has more reports than a page holds, so a search reads two pages", async () => {
    const first = await search.jobList({ query: "report", limit: 1_000 });

    expect(REPORTS).toBeGreaterThan(1_000);
    expect(first.jobs).toHaveLength(1_000);
    expect(first.nextCursor).toBeDefined();
  });

  it("finds names by their folded words, a host in Unicode, and runs of text without spaces", async () => {
    expect(await namesOf("cafe menu")).toEqual(["Café Menü Résumé.pdf"]);
    expect(await namesOf("STRASSE")).toEqual(["Straße Übersicht.pdf"]);
    expect(await namesOf("lodz")).toEqual(["Łódź photos 2026.zip"]);
    expect(await namesOf("bücher")).toEqual(["katalog.pdf"]);
    expect(await namesOf("動画")).toEqual(["東京タワー動画.mp4", "東京動画.mp4"]);
    expect(await namesOf("東京動画")).toEqual(["東京動画.mp4"]);
  });
});

describe("a slow search in the fake engine", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it("answers a query with the slow word late, and others at once", async () => {
    const engine = new FakeEngine(SCENARIOS.search, NOW);
    let isAnswered = false;
    void engine.jobList({ query: "slow notes" }).then(() => (isAnswered = true));
    await vi.advanceTimersByTimeAsync(SLOW_SEARCH_MS - 1);
    expect(isAnswered).toBe(false);
    await vi.advanceTimersByTimeAsync(1);
    expect(isAnswered).toBe(true);

    let isQuick = false;
    void engine.jobList({ query: "report" }).then(() => (isQuick = true));
    await vi.advanceTimersByTimeAsync(0);
    expect(isQuick).toBe(true);
  });
});

describe("the search scenario's large history", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it("has archives enough to fill six pages, each page of a search for them taking its time", async () => {
    const engine = new FakeEngine(SCENARIOS.search, NOW);
    expect(ARCHIVES).toBeGreaterThan(5_000);
    let isRead = false;

    void engine.jobList({ query: "archive", limit: 1_000 }).then((page) => (isRead = page.nextCursor !== undefined));
    await vi.advanceTimersByTimeAsync(PAGE_READ_MS - 1);
    expect(isRead).toBe(false);
    await vi.advanceTimersByTimeAsync(1);

    expect(isRead).toBe(true);
    expect(engine.queryReads).toEqual([{ query: "archive", limit: 1_000 }]);
  });
});

describe("the busy search scenario", () => {
  it("changes four downloads between running and paused on every tick, and says so to its listeners", () => {
    const scenario = SCENARIOS["search-busy"];
    const engine = new FakeEngine(scenario, NOW);
    const heard: EngineNotification[] = [];
    engine.bus.listen((notification) => heard.push(notification));

    engine.tick(NOW);
    engine.tick(NOW + 1);

    const states = heard.filter((notification) => notification.method === "job.state").map((notification) => (notification.params as { job: { name: string; state: string } }).job);
    expect(states.map((job) => job.state)).toEqual(["paused", "paused", "paused", "paused", "active", "active", "active", "active"]);
    expect(new Set(states.map((job) => job.name))).toEqual(new Set(BUSY_NAMES));
    expect(scenario.progressEveryMs).toBe(BUSY_TICK_MS);
  });
});

describe("job.list order in the fake engine", () => {
  const byName = { by: "name", direction: "ascending" } as const;

  async function pagedNames(engine: FakeEngine, params: Parameters<FakeEngine["jobList"]>[0]): Promise<string[]> {
    const listed: string[] = [];
    let cursor: string | undefined;
    do {
      const page = await engine.jobList({ ...params, limit: 3, ...(cursor === undefined ? {} : { cursor }) });
      listed.push(...page.jobs.map((entry) => entry.name));
      cursor = page.nextCursor;
    } while (cursor !== undefined);
    return listed;
  }

  it("sorts names ignoring case and accents, and pages through the sort", async () => {
    const engine = new FakeEngine(SCENARIOS.all, NOW);
    const all = (await engine.jobList({ sort: byName })).jobs.map((entry) => entry.name);
    const keys = all.map(folded);

    expect(await pagedNames(engine, { sort: byName })).toEqual(all);
    expect(await pagedNames(engine, { sort: { ...byName, direction: "descending" } })).toEqual([...all].reverse());
    expect(all.length).toBeGreaterThan(3);
    expect(keys.every((key, index) => index === 0 || (keys[index - 1] ?? "") <= key)).toBe(true);
  });

  it("ignores case in names", async () => {
    const engine = new FakeEngine(SCENARIOS.all, NOW);
    await engine.jobAdd({ inputs: ["https://example.com/Zz-sort.iso", "https://example.com/Aa-sort.iso", "https://example.com/ab-sort.iso"] });
    const names = (await engine.jobList({ sort: byName })).jobs.map((entry) => entry.name).filter((name) => name.endsWith("-sort.iso"));

    expect(names).toEqual(["Aa-sort.iso", "ab-sort.iso", "Zz-sort.iso"]);
  });

  it("puts unknown sizes before every known one", async () => {
    const engine = new FakeEngine(SCENARIOS.all, NOW);
    const sizes = (await engine.jobList({ sort: { by: "size", direction: "ascending" } })).jobs.map((entry) => entry.totalBytes);
    const firstKnown = sizes.findIndex((size) => size !== undefined);

    expect(sizes.slice(firstKnown).every((size) => size !== undefined)).toBe(true);
    expect(sizes.slice(firstKnown)).toEqual([...sizes.slice(firstKnown)].sort((left, right) => (left ?? 0) - (right ?? 0)));
  });

  it("sorts states by their place in a job's life", async () => {
    const engine = new FakeEngine(SCENARIOS.all, NOW);
    const states = (await engine.jobList({ sort: { by: "state", direction: "ascending" } })).jobs.map((entry) => entry.state);
    const life = ["queued", "starting", "resolving", "active", "waiting", "paused", "verifying", "post_processing", "failed", "complete"];

    expect(states.map((state) => life.indexOf(state))).toEqual(states.map((state) => life.indexOf(state)).sort((left, right) => left - right));
    expect(new Set(states).size).toBeGreaterThan(2);
  });

  it("sorts checksums by what they found: a mismatch, unverified, verified, then none", async () => {
    const engine = new FakeEngine(SCENARIOS.integrity, NOW);
    const found = [
      ["failed-checksum-mismatch.iso", "failed-blocks-in-segment-map.iso"],
      ["unverified-sha256.iso", "verifying-63-percent.iso", "unsupported-plugin-algorithm.iso", "ignored-digest-not-yet-verified.iso", "failed-blocks-paused.iso", "downloads-then-verifies.iso", "downloads-then-mismatches.iso"],
      ["verified-two-origins.iso", "weak-md5-and-sha1.iso", "ignored-server-digest.iso"],
      ["no-checksum.iso", "ignored-overreaching-digest.iso"],
    ];
    const groupOf = (name: string) => found.findIndex((group) => group.includes(name));
    const names = (await engine.jobList({ sort: { by: "checksum", direction: "ascending" } })).jobs.map((entry) => entry.name);

    expect(names.map(groupOf)).toEqual(found.flatMap((group, index) => group.map(() => index)));
  });

  it("refuses a cursor of the same sort in the other direction", async () => {
    const engine = new FakeEngine(SCENARIOS.all, NOW);
    const first = await engine.jobList({ limit: 1, sort: byName });

    await expect(engine.jobList({ cursor: first.nextCursor ?? "", sort: { ...byName, direction: "descending" } })).rejects.toMatchObject({ data: { field: "cursor" } });
  });

  it("tells the total on the first page only and refuses a cursor of another order", async () => {
    const engine = new FakeEngine(SCENARIOS.all, NOW);
    const first = await engine.jobList({ limit: 1, sort: byName });
    const second = await engine.jobList({ limit: 1, sort: byName, cursor: first.nextCursor ?? "" });

    expect(first.total).toBe((await engine.jobList({})).jobs.length);
    expect(second.total).toBeUndefined();
    await expect(engine.jobList({ cursor: first.nextCursor ?? "" })).rejects.toMatchObject({ data: { field: "cursor" } });
    await expect(engine.jobList({ cursor: first.nextCursor ?? "", sort: { by: "size", direction: "ascending" } })).rejects.toMatchObject({ data: { field: "cursor" } });
  });
});

describe("job.list ids in the fake engine", () => {
  const bySize = { by: "size", direction: "descending" } as const;

  it("answers with the ids of each page alone, in its order and paged by its cursor", async () => {
    const engine = new FakeEngine(SCENARIOS.all, NOW);
    const jobs = (await engine.jobList({ sort: bySize })).jobs.map((entry) => entry.id);
    const ids: string[] = [];
    let cursor: string | undefined;
    do {
      const page = await engine.jobList({ sort: bySize, fields: "ids", limit: 2, ...(cursor === undefined ? {} : { cursor }) });
      expect(page.jobs).toEqual([]);
      ids.push(...(page.ids ?? []));
      cursor = page.nextCursor;
    } while (cursor !== undefined);

    expect(ids).toEqual(jobs);
  });

  it("keeps only the jobs an ids filter names, without a total, and refuses a list of none or too many", async () => {
    const engine = new FakeEngine(SCENARIOS.all, NOW);
    const jobs = (await engine.jobList({})).jobs.map((entry) => entry.id);
    const named = [jobs[2] ?? "", "01J00000000000000000000000", jobs[0] ?? ""];
    const page = await engine.jobList({ ids: named });

    expect(page.jobs.map((entry) => entry.id)).toEqual([jobs[0], jobs[2]]);
    expect(page.total).toBeUndefined();
    await expect(engine.jobList({ ids: [] })).rejects.toMatchObject({ data: { field: "ids" } });
    await expect(engine.jobList({ ids: Array.from({ length: 1_001 }, () => named[1] ?? "") })).rejects.toMatchObject({ data: { field: "ids" } });
  });
});
