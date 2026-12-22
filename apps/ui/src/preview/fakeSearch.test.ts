import { describe, expect, it } from "vitest";

import { FakeEngine } from "./engine";
import { SCENARIOS } from "./scenario";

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
