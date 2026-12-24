import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { job } from "../sidebar/fixtures";
import { FIRST, harness, progress, SECOND, settle } from "../testing/requestHarness";

describe("createRequest", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it("reads the options of the job when it starts", async () => {
    const fake = harness({ j1: FIRST });
    expect(fake.live.isLoaded()).toBe(false);
    await settle();

    expect(fake.live.request()).toEqual(FIRST);
    expect(fake.live.isLoaded()).toBe(true);
    expect(fake.reads).toEqual(["j1"]);
    fake.dispose();
  });

  it("shows nothing of the job before it when another is selected, until its first reply", async () => {
    const fake = harness({ j1: FIRST, j2: SECOND });
    await settle();

    fake.select(job("j2", { state: "paused" }));
    expect(fake.live.request()).toBeUndefined();
    expect(fake.live.isLoaded()).toBe(false);
    await settle();

    expect(fake.live.request()).toEqual(SECOND);
    fake.dispose();
  });

  it("clears the failure of one job when another is selected", async () => {
    const fake = harness({ j1: FIRST, j2: SECOND }, undefined, { isLocked: true });
    await settle();
    expect(fake.live.failure()).toBeDefined();

    fake.keychain.isLocked = false;
    fake.select(job("j2", { state: "paused" }));
    expect(fake.live.failure()).toBeUndefined();
    await settle();

    expect(fake.live.request()).toEqual(SECOND);
    fake.dispose();
  });

  it("keeps what it shows while a state change is read again", async () => {
    const fake = harness({ j1: FIRST });
    await settle();

    fake.receive("job.state", { id: "j1", previous: "paused", current: "queued", view: job("j1", { state: "queued" }) });

    expect(fake.live.request()).toEqual(FIRST);
    await settle();
    expect(fake.reads).toEqual(["j1", "j1"]);
    fake.dispose();
  });

  it("reads a job again when it is updated", async () => {
    const fake = harness({ j1: FIRST });
    await settle();

    fake.receive("job.updated", { job: { ...fake.job(), queue: "q2" } });
    await settle();

    expect(fake.reads).toEqual(["j1", "j1"]);
    fake.dispose();
  });

  it("does not read again for a running job's progress", async () => {
    const fake = harness({ j1: FIRST }, job("j1", { state: "active" }));
    await settle();

    fake.receive("job.progress", progress(10));
    fake.receive("job.progress", progress(20));
    await settle();

    expect(fake.reads).toEqual(["j1"]);
    fake.dispose();
  });

  it("reads a running job once when an update with the same fields arrives among progress", async () => {
    const fake = harness({ j1: FIRST }, job("j1", { state: "active" }));
    await settle();

    fake.receive("job.progress", progress(10));
    fake.receive("job.updated", { job: fake.job() });
    fake.receive("job.progress", progress(20));
    await settle();

    expect(fake.reads).toEqual(["j1", "j1"]);
    fake.dispose();
  });

  it("reads nothing while the window is hidden, and once when it shows", async () => {
    const fake = harness({ j1: FIRST }, undefined, { isHidden: true });
    await settle();
    expect(fake.reads).toEqual([]);

    fake.setVisible(true);
    await settle();

    expect(fake.reads).toEqual(["j1"]);
    fake.dispose();
  });

  it("does not read again when the window shows after the options were read", async () => {
    const fake = harness({ j1: FIRST });
    await settle();

    fake.setVisible(false);
    fake.setVisible(true);
    await settle();

    expect(fake.reads).toEqual(["j1"]);
    fake.dispose();
  });

  it("reads what changed while the window was hidden when it shows", async () => {
    const fake = harness({ j1: FIRST });
    await settle();
    fake.setVisible(false);
    fake.receive("job.state", { id: "j1", previous: "paused", current: "queued", view: job("j1", { state: "queued" }) });
    await settle();
    expect(fake.reads).toEqual(["j1"]);

    fake.setVisible(true);
    await settle();

    expect(fake.reads).toEqual(["j1", "j1"]);
    fake.dispose();
  });
});
