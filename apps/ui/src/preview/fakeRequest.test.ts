import { describe, expect, it } from "vitest";

import { FakeEngine } from "./engine";
import { SCENARIOS } from "./scenario";

const NOW = 1_800_000_000;
const SITE = "https://files.example.org/a.zip";
const SAME_SITE = "https://files.example.org/b.zip";
const OTHER_SITE = "https://other.example.org/c.zip";

const engine = () => new FakeEngine(SCENARIOS.empty, NOW);

describe("request options in the fake engine", () => {
  it("gives each entry its own options in place of the shared ones and shows only names", async () => {
    const fake = engine();
    const shared = { headers: [{ name: "X-Shared", value: "s3cret" }], userAgent: "Shared/1", maxConnections: 2, referrer: "https://files.example.org/private?sig=1" };
    const inputs = [SITE, { input: OTHER_SITE, options: { headers: [], referrer: null, cookies: "b=1; c=2" } }, { input: SAME_SITE, options: { userAgent: null, maxConnections: 4 } }];

    const added = await fake.jobAdd({ inputs, options: shared });

    const views = await Promise.all(added.jobs.map(async (job) => fake.jobGet({ id: job.id, include: ["request"] })));
    expect(views.map((view) => [view.request, view.maxConnections])).toEqual([
      [{ userAgent: "Shared/1", referrerOrigin: "https://files.example.org", headerNames: ["X-Shared"] }, 2],
      [{ userAgent: "Shared/1", cookies: { count: 2, names: ["b", "c"] } }, 2],
      [{ referrerOrigin: "https://files.example.org", headerNames: ["X-Shared"] }, 4],
    ]);
    expect(JSON.stringify(views)).not.toMatch(/s3cret|private|b=1/);
  });

  it("refuses one bad entry with the engine's words and path and adds nothing", async () => {
    const fake = engine();
    const inputs = [SITE, { input: SAME_SITE, options: { headers: [{ name: "X-Token", value: "t0ken\n" }] } }];

    await expect(fake.jobAdd({ inputs })).rejects.toMatchObject({
      code: 1104,
      message: "headers[0] may hold only printable ASCII characters",
      data: { kind: "invalid_input", field: "headers", path: "inputs[1].options.headers[0].value" },
    });
    expect((await fake.jobList()).jobs).toEqual([]);
  });

  it("refuses shared cookies that two sites would take, unless the other site replaces them", async () => {
    const fake = engine();
    const options = { cookies: "bank=1", headers: [{ name: "Authorization", value: "Bearer x" }] };

    await expect(fake.jobAdd({ inputs: [SITE, OTHER_SITE], options })).rejects.toMatchObject({
      message: "the shared cookies would reach more than one site; give each input its own",
      data: { kind: "invalid_input", field: "cookies", path: "options.cookies" },
    });
    await expect(fake.jobAdd({ inputs: [SITE, { input: OTHER_SITE, options: { cookies: null } }], options })).rejects.toMatchObject({
      data: { kind: "invalid_input", field: "headers", path: "options.headers" },
    });
    const added = await fake.jobAdd({ inputs: [SITE, { input: OTHER_SITE, options: { cookies: null, headers: [] } }], options });
    expect(added.jobs).toHaveLength(2);
    const spread = await fake.jobAdd({ inputs: [SITE, OTHER_SITE], options: { referrer: "https://example.org/page" }, onDuplicate: "add" });
    expect(spread.jobs).toHaveLength(2);
  });

  it("keeps saved secrets on their site when a link is refreshed", async () => {
    const fake = engine();
    const options = { cookies: "bank=1", headers: [{ name: "Authorization", value: "Bearer x" }], userAgent: "Mine/1" };
    const [job] = (await fake.jobAdd({ inputs: [SITE], options })).jobs;
    const id = job?.id ?? "";

    expect((await fake.jobRefreshSource({ id, input: SAME_SITE })).input).toBe(SAME_SITE);
    await expect(fake.jobRefreshSource({ id, input: OTHER_SITE })).rejects.toMatchObject({
      code: 1104,
      data: { kind: "invalid_input", field: "cookies", path: "cookies" },
    });
    await fake.jobUpdate({ id, cookies: null });
    await expect(fake.jobRefreshSource({ id, input: OTHER_SITE })).rejects.toMatchObject({
      data: { kind: "invalid_input", field: "headers", path: "headers" },
    });
    await fake.jobUpdate({ id, headers: [] });
    expect((await fake.jobRefreshSource({ id, input: OTHER_SITE })).input).toBe(OTHER_SITE);
    expect((await fake.jobGet({ id, include: ["request"] })).request).toEqual({ userAgent: "Mine/1" });
  });

  it("lists a skipped input with options as not applied", async () => {
    const fake = engine();
    await fake.jobAdd({ inputs: [SITE] });

    const added = await fake.jobAdd({ inputs: [OTHER_SITE, { input: SITE, options: { cookies: "a=1" } }], onDuplicate: "skip" });

    expect(added.requestOptionsNotApplied).toEqual([1]);
  });

  it("replaces and clears options with job.update and refuses as the engine does", async () => {
    const fake = engine();
    const [job] = (await fake.jobAdd({ inputs: [SITE], options: { cookies: "a=1", userAgent: "Agent/1" } })).jobs;
    const id = job?.id ?? "";

    await fake.jobUpdate({ id, cookies: null, headers: [{ name: "Authorization", value: "Bearer x" }], maxConnections: 8 });

    const view = await fake.jobGet({ id, include: ["request"] });
    expect([view.request, view.maxConnections]).toEqual([{ userAgent: "Agent/1", headerNames: ["Authorization"] }, 8]);
    await expect(fake.jobUpdate({ id, maxConnections: 33 })).rejects.toMatchObject({
      message: "connections must be 1 to 32",
      data: { kind: "invalid_input", field: "maxConnections", path: "maxConnections" },
    });
    await expect(fake.jobProbe({ input: SITE, options: { referrer: "ftp://example.org/" } })).rejects.toMatchObject({
      message: "the referrer must be an http or https URL",
      data: { kind: "invalid_input", field: "referrer", path: "options.referrer" },
    });
  });

  it("keeps each job's own download limit as the engine does: shared, per entry, updated, cleared, refused", async () => {
    const fake = engine();
    const inputs = [SITE, { input: SAME_SITE, options: { downloadLimit: 2_000_000 } }, { input: OTHER_SITE, options: { downloadLimit: null } }];

    const added = await fake.jobAdd({ inputs, options: { downloadLimit: 500_000 } });

    expect(added.jobs.map((job) => job.downloadLimit)).toEqual([500_000, 2_000_000, undefined]);
    const id = added.jobs[0]?.id ?? "";
    expect((await fake.jobUpdate({ id, downloadLimit: 1_000 })).downloadLimit).toBe(1_000);
    expect((await fake.jobUpdate({ id, downloadLimit: null })).downloadLimit).toBeUndefined();
    const outOfRange = { name: "outOfRange", min: 1_000, max: 100_000_000_000 };
    await expect(fake.jobUpdate({ id, downloadLimit: 999 })).rejects.toMatchObject({
      message: "a speed limit must be from 1KB to 100GB per second",
      data: { kind: "invalid_input", field: "downloadLimit", path: "downloadLimit", rule: outOfRange },
    });
    await expect(fake.jobAdd({ inputs: [SITE, { input: SAME_SITE, options: { downloadLimit: 0 } }], onDuplicate: "add" })).rejects.toMatchObject({
      data: { kind: "invalid_input", field: "downloadLimit", path: "inputs[1].options.downloadLimit", rule: outOfRange },
    });
  });

  it("refuses a link with limit-capped in it an own limit above 2 MB/s, with that bound as the rule", async () => {
    const fake = engine();
    const capped = "https://files.example.org/limit-capped.zip";

    await expect(fake.jobAdd({ inputs: [SITE, { input: capped, options: { downloadLimit: 2_000_001 } }] })).rejects.toMatchObject({
      data: { kind: "invalid_input", field: "downloadLimit", path: "inputs[1].options.downloadLimit", rule: { name: "outOfRange", min: 1_000, max: 2_000_000 } },
    });
    expect((await fake.jobAdd({ inputs: [{ input: capped, options: { downloadLimit: 2_000_000 } }] })).jobs[0]?.downloadLimit).toBe(2_000_000);
  });
});
