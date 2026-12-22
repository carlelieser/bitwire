import { describe, expect, it } from "vitest";

import { FakeEngine } from "./engine";
import { SCENARIOS } from "./scenario";

const NOW = 1_800_000_000;
const SITE = "https://files.example.org/a.zip";
const OTHER_SITE = "https://other.example.org/c.zip";
const PLAIN = "http://files.example.org/a.zip";
const PASSWORD = { scheme: "password", userName: "ann-us3r", password: "pa55-s3cret" } as const;

const engine = () => new FakeEngine(SCENARIOS.empty, NOW);

describe("credentials in the fake engine", () => {
  it("shows only their scheme, and replaces and clears them as job.update does", async () => {
    const fake = engine();
    const [job] = (await fake.jobAdd({ inputs: [SITE], options: { credentials: PASSWORD } })).jobs;
    const id = job?.id ?? "";
    const request = async () => (await fake.jobGet({ id, include: ["request"] })).request;

    expect(await request()).toEqual({ credentials: { scheme: "password", allowUnencrypted: false } });
    await fake.jobUpdate({ id, credentials: { scheme: "bearer", token: "t0ken-s3cret" } });
    expect(await request()).toEqual({ credentials: { scheme: "bearer", allowUnencrypted: false } });
    await fake.jobUpdate({ id, credentials: null });
    expect(await request()).toEqual({});
  });

  it("moves a link's user name and password into credentials and out of the link", async () => {
    const fake = engine();

    const [job] = (await fake.jobAdd({ inputs: ["https://ann-us3r:pa55-s3cret@files.example.org/a.zip"] })).jobs;

    const fetched = await fake.jobGet({ id: job?.id ?? "", include: ["request"] });
    expect(fetched.input).toBe(SITE);
    expect(fetched.request).toEqual({ credentials: { scheme: "password", allowUnencrypted: false } });
    expect(JSON.stringify([fetched, await fake.jobList()])).not.toMatch(/ann-us3r|pa55-s3cret/);
  });

  it("lets a link's login cross unencrypted only from an http link", async () => {
    const fake = engine();

    const [job] = (await fake.jobAdd({ inputs: ["http://ann-us3r:pa55-s3cret@files.example.org/a.zip"] })).jobs;

    const fetched = await fake.jobGet({ id: job?.id ?? "", include: ["request"] });
    expect(fetched.request).toEqual({ credentials: { scheme: "password", allowUnencrypted: true } });
  });

  it("takes a user name in any script and refuses a link's colon at the link", async () => {
    const fake = engine();
    const link = "https://ann%3Ax:pa55-s3cret@files.example.org/a.zip";

    await fake.jobAdd({ inputs: [SITE], options: { credentials: { ...PASSWORD, userName: "Zoë 名前" } } });
    await expect(fake.jobAdd({ inputs: [link] })).rejects.toMatchObject({ data: { field: "credentials", path: "inputs[0]" } });
    await expect(fake.jobAdd({ inputs: [SITE, { input: link }] })).rejects.toMatchObject({ data: { path: "inputs[1].input" } });
    await expect(fake.jobProbe({ input: link })).rejects.toMatchObject({ data: { path: "input" } });
  });

  it("refuses them where the engine does, with its path", async () => {
    const fake = engine();
    const colon = { ...PASSWORD, userName: "ann:x" };

    await expect(fake.jobAdd({ inputs: [PLAIN], options: { credentials: PASSWORD } })).rejects.toMatchObject({
      data: { kind: "invalid_input", field: "credentials", path: "options.credentials" },
    });
    await expect(fake.jobAdd({ inputs: [SITE, OTHER_SITE], options: { credentials: PASSWORD } })).rejects.toMatchObject({
      message: "the shared credentials would reach more than one site; give each input its own",
    });
    await expect(fake.jobAdd({ inputs: [{ input: SITE, options: { credentials: colon } }] })).rejects.toMatchObject({
      message: "the user name must not hold a colon",
      data: { path: "inputs[0].options.credentials.userName" },
    });
    await expect(fake.jobProbe({ input: PLAIN, options: { credentials: PASSWORD } })).rejects.toMatchObject({
      data: { path: "options.credentials" },
    });
    const [job] = (await fake.jobAdd({ inputs: [PLAIN] })).jobs;
    await expect(fake.jobUpdate({ id: job?.id ?? "", credentials: PASSWORD })).rejects.toMatchObject({
      data: { path: "credentials" },
    });
    await expect(fake.jobUpdate({ id: job?.id ?? "", credentials: { scheme: "bearer", token: "a b" } })).rejects.toMatchObject({
      data: { path: "credentials.token" },
    });
  });

  it("refuses a new link on another site while the job has credentials", async () => {
    const fake = engine();
    const [job] = (await fake.jobAdd({ inputs: [SITE], options: { credentials: PASSWORD } })).jobs;
    const id = job?.id ?? "";

    await expect(fake.jobRefreshSource({ id, input: OTHER_SITE })).rejects.toMatchObject({
      data: { kind: "invalid_input", field: "credentials" },
    });
    expect((await fake.jobRefreshSource({ id, input: "https://files.example.org/b.zip" })).input).toBe("https://files.example.org/b.zip");
  });
});
