import { describe, expect, it } from "vitest";

import type { EngineNotification } from "../engine/transport";
import { FakeEngine } from "./engine";
import { SCENARIOS } from "./scenario";

const NOW = 1_800_000_000;
const MB = 1_000_000;

describe("checksums", () => {
  const SMALL = "https://example.com/small-file.bin";
  const SUM = "ab".repeat(32);
  const startWith = () => {
    const engine = new FakeEngine(SCENARIOS.integrity, NOW);
    const events: EngineNotification[] = [];
    engine.bus.listen((notification) => events.push(notification));
    const add = async (checksum: string) => (await engine.jobAdd({ inputs: [{ input: SMALL, name: "mine.bin", checksum }] })).jobs[0];
    const run = (seconds: number) => {
      for (let second = 1; second <= seconds; second += 1) {
        engine.tick(NOW + second);
      }
    };
    return { engine, events, add, run };
  };

  it("keeps the name and the user's checksum an entry came with", async () => {
    const added = await startWith().add(`SHA-256:${SUM.toUpperCase()}`);

    expect(added).toMatchObject({ name: "mine.bin", checksums: [{ algorithm: "sha256", expected: SUM, origin: "user", status: "unverified", isWeak: false }] });
  });

  it("finds a published checksum only while discovery is on", async () => {
    const off = new FakeEngine(SCENARIOS.integrity, NOW);
    const on = new FakeEngine(SCENARIOS["published-checksums"], NOW);
    const input = "https://downloads.example.com/published.iso?token=1";

    expect((await off.jobProbe({ input })).publishedChecksum).toBeUndefined();
    expect((await on.jobProbe({ input })).publishedChecksum?.url).toBe("https://downloads.example.com/published.iso.sha256");
    expect((await on.jobProbe({ input: "https://downloads.example.com/plain.iso" })).publishedChecksum).toBeUndefined();
  });

  it("keeps a published checksum with its sidecar file as the origin", async () => {
    const engine = new FakeEngine(SCENARIOS.integrity, NOW);

    const { jobs } = await engine.jobAdd({ inputs: [{ input: "https://downloads.example.com/x.iso", checksum: `md5:${"c".repeat(32)}`, publishedChecksum: `sha256:${SUM}` }] });

    expect(jobs[0]?.checksums?.map((entry) => entry.origin)).toEqual(["user", "sidecar"]);
  });

  it("shows failed blocks as not written until the job downloads again", async () => {
    const engine = new FakeEngine(SCENARIOS.integrity, NOW);
    const failed = (await engine.jobList()).jobs.find((entry) => entry.name === "failed-blocks-in-segment-map.iso");
    const id = failed?.id ?? "";

    const before = (await engine.jobGet({ id, include: ["segments"] })).segments;
    await engine.jobRetry({ ids: [id], isRestart: true });
    const after = (await engine.jobGet({ id, include: ["segments"] })).segments;

    expect(before?.failed).toEqual([[300 * MB, 340 * MB], [720 * MB, 728 * MB]]);
    expect(before?.complete).toEqual([[0, 300 * MB], [340 * MB, 640 * MB]]);
    expect(after?.failed).toBeUndefined();
  });

  it("refuses a checksum nothing recognizes, as the engine does", async () => {
    await expect(startWith().add("abc")).rejects.toMatchObject({ code: 1104, message: '"abc" is not a recognized checksum', data: { kind: "invalid_input" } });
  });

  it("replaces and removes the user's checksum and keeps the others", async () => {
    const { engine } = startWith();
    const two = (await engine.jobList()).jobs.find((entry) => entry.name === "unsupported-plugin-algorithm.iso");

    await engine.jobUpdate({ id: two?.id ?? "", checksum: `md5:${"c".repeat(32)}` });
    expect((await engine.jobGet({ id: two?.id ?? "" })).checksums?.map((entry) => [entry.algorithm, entry.origin])).toEqual([["md5", "user"], ["xxh3", "plugin"], ["sha256", "sidecar"]]);
    await engine.jobUpdate({ id: two?.id ?? "", checksum: null });

    expect((await engine.jobGet({ id: two?.id ?? "" })).checksums?.map((entry) => entry.origin)).toEqual(["plugin", "sidecar"]);
  });

  it("verifies a finished download, reporting the bytes hashed, and completes it", async () => {
    const { engine, events, add, run } = startWith();
    const added = await add(`sha256:${SUM}`);

    run(30);

    const hashed = events.flatMap((event) => (event.method === "job.progress" ? (event.params as { jobs: { id: string; verifiedBytes?: number }[] }).jobs : [])).filter((progress) => progress.id === added?.id && progress.verifiedBytes !== undefined);
    expect(hashed.length).toBeGreaterThan(1);
    expect(hashed.map((progress) => progress.verifiedBytes)).toEqual([...hashed.map((progress) => progress.verifiedBytes)].sort((left, right) => (left ?? 0) - (right ?? 0)));
    expect(Math.max(...hashed.map((progress) => progress.verifiedBytes ?? 0))).toBeLessThan(added?.totalBytes ?? 0);
    expect(await engine.jobGet({ id: added?.id ?? "" })).toMatchObject({ state: "complete", checksums: [{ status: "verified", actual: SUM }] });
  });

  it("fails a download whose digest ends in dead, with the digest it computed", async () => {
    const { engine, add, run } = startWith();
    const added = await add(`sha256:${SUM.slice(0, -4)}dead`);

    run(30);

    expect(await engine.jobGet({ id: added?.id ?? "" })).toMatchObject({ state: "failed", error: { kind: "checksum_mismatch" }, checksums: [{ status: "mismatch", actual: `${SUM.slice(0, -4)}beef` }] });
  });

  it("completes a download whose only checksum no verifier handles, unenforced", async () => {
    const { engine, add, run } = startWith();
    const added = await add("xxh3:2d06800538d394c2");

    run(30);

    expect(await engine.jobGet({ id: added?.id ?? "" })).toMatchObject({ state: "complete", checksums: [{ algorithm: "xxh3", status: "unsupported" }] });
  });

  it("holds the job set part-way through verifying at the same share", async () => {
    const { events, run } = startWith();

    run(3);

    const shares = events.flatMap((event) => (event.method === "job.progress" ? (event.params as { jobs: { completedBytes: number; verifiedBytes?: number }[] }).jobs : [])).filter((progress) => progress.verifiedBytes === 630_000_000);
    expect(shares.map((progress) => progress.completedBytes)).toEqual([1_000_000_000, 1_000_000_000, 1_000_000_000]);
  });

  it("clears what verifying found when a failed job downloads again", async () => {
    const { engine, add, run } = startWith();
    const added = await add(`sha256:${SUM.slice(0, -4)}dead`);
    run(30);

    await engine.jobRetry({ ids: [added?.id ?? ""], isRestart: true });

    expect((await engine.jobGet({ id: added?.id ?? "" })).checksums).toEqual([expect.objectContaining({ status: "unverified" })]);
  });

  it("drops a failed piece on a retry and keeps an ignored one", async () => {
    const { engine } = startWith();
    const jobs = (await engine.jobList()).jobs;
    const failed = jobs.find((entry) => entry.name === "failed-blocks-in-segment-map.iso")?.id ?? "";
    const pieces = async (id: string) => ((await engine.jobGet({ id })).checksums ?? []).filter((checksum) => checksum.range !== undefined);

    await engine.jobRetry({ ids: [failed] });

    expect(await pieces(failed)).toEqual([]);
    const ignored = jobs.find((entry) => entry.name === "ignored-server-digest.iso");
    expect(ignored?.checksums?.find((checksum) => checksum.range !== undefined)?.status).toBe("ignored");
  });
});
