import { describe, expect, it } from "vitest";

import { FakeEngine } from "./engine";
import { SCENARIOS } from "./scenario";
import { jobWords, searchWords } from "./searchWords";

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
