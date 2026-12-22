import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { EngineApi, type RequestView } from "../engine/rpc.gen";
import { JobTable, type Row } from "../jobs/table";
import { job } from "../sidebar/fixtures";
import { createRoot, createSignal } from "solid-js";
import { FIRST, harness, SECOND, settle } from "../testing/requestHarness";
import { createRequest } from "./requestLive";
import { RETRY_FIRST_MS } from "./retry";

describe("createRequest, failing and returning", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it("stops retrying a failed read while the window is hidden, and tries again when it shows", async () => {
    const fake = harness({ j1: FIRST }, undefined, { isLocked: true });
    await settle();
    fake.setVisible(false);
    await vi.advanceTimersByTimeAsync(60_000);
    expect(fake.reads).toEqual(["j1"]);

    fake.keychain.isLocked = false;
    fake.setVisible(true);
    await settle();

    expect(fake.live.request()).toEqual(FIRST);
    expect(fake.live.failure()).toBeUndefined();
    fake.dispose();
  });

  it("reads nothing while the engine is away, and at once when it returns", async () => {
    const fake = harness({ j1: FIRST }, undefined, { isAway: true });
    await vi.advanceTimersByTimeAsync(60_000);
    expect(fake.reads).toEqual([]);

    fake.setConnected(true);
    await settle();

    expect(fake.live.request()).toEqual(FIRST);
    fake.dispose();
  });

  it("reads again when the engine returns, keeping what it showed meanwhile", async () => {
    const fake = harness({ j1: FIRST });
    await settle();
    fake.setConnected(false);
    expect(fake.live.request()).toEqual(FIRST);

    fake.setConnected(true);
    await settle();

    expect(fake.reads).toEqual(["j1", "j1"]);
    expect(fake.live.request()).toEqual(FIRST);
    fake.dispose();
  });

  it("shows a failure, tries again on its own, and clears it when a read answers", async () => {
    const fake = harness({ j1: FIRST }, undefined, { isLocked: true });
    await settle();
    expect(fake.live.failure()).toBeDefined();
    expect(fake.live.isLoaded()).toBe(false);

    fake.keychain.isLocked = false;
    await vi.advanceTimersByTimeAsync(RETRY_FIRST_MS);

    expect(fake.live.failure()).toBeUndefined();
    expect(fake.live.request()).toEqual(FIRST);
    fake.dispose();
  });

  it("tries again at once when asked", async () => {
    const fake = harness({ j1: FIRST }, undefined, { isLocked: true });
    await settle();
    fake.keychain.isLocked = false;

    fake.live.retry();
    await settle();

    expect(fake.live.failure()).toBeUndefined();
    expect(fake.live.request()).toEqual(FIRST);
    expect(fake.reads).toEqual(["j1", "j1"]);
    fake.dispose();
  });

  it("starts the delays again after a retry the person asked for", async () => {
    const fake = harness({ j1: FIRST }, undefined, { isLocked: true });
    await settle();
    await vi.advanceTimersByTimeAsync(RETRY_FIRST_MS);
    expect(fake.reads).toHaveLength(2);

    fake.live.retry();
    await settle();
    expect(fake.reads).toHaveLength(3);
    await vi.advanceTimersByTimeAsync(RETRY_FIRST_MS - 1);
    expect(fake.reads).toHaveLength(3);
    await vi.advanceTimersByTimeAsync(1);
    expect(fake.reads).toHaveLength(4);
    fake.dispose();
  });

  it("reads again when the engine returns while a read has failed", async () => {
    const fake = harness({ j1: FIRST }, undefined, { isLocked: true });
    await settle();
    expect(fake.live.failure()).toBeDefined();

    fake.keychain.isLocked = false;
    fake.setConnected(false);
    fake.setConnected(true);
    await settle();

    expect(fake.live.request()).toEqual(FIRST);
    expect(fake.live.failure()).toBeUndefined();
    expect(fake.reads).toEqual(["j1", "j1"]);
    fake.dispose();
  });

  it("reads an unreadable key again only for Retry, the window shown again, a reconnect, or another job", async () => {
    const fake = harness({ j1: FIRST, j2: SECOND }, undefined, { isLocked: true, detail: "credentials_unreadable" });
    await settle();
    await vi.advanceTimersByTimeAsync(60_000);
    expect(fake.reads).toEqual(["j1"]);

    fake.setVisible(false);
    fake.setVisible(true);
    await settle();
    expect(fake.reads).toEqual(["j1", "j1"]);

    fake.setConnected(false);
    fake.setConnected(true);
    await settle();
    expect(fake.reads).toEqual(["j1", "j1", "j1"]);

    fake.live.retry();
    await settle();
    expect(fake.reads).toEqual(["j1", "j1", "j1", "j1"]);

    fake.select(job("j2", { state: "paused" }));
    await settle();
    expect(fake.reads).toEqual(["j1", "j1", "j1", "j1", "j2"]);
    fake.dispose();
  });

  it("shows nothing of job A when its answer arrives after job B was selected", async () => {
    const answers = new Map<string, (view: RequestView) => void>();
    const api = new EngineApi({
      call: (_method, params) => new Promise((resolve) => answers.set((params as { id: string }).id, (request) => resolve({ request }))),
    });
    const table = new JobTable();
    table.load([job("j1", { state: "paused" })]);
    const [row, setRow] = createSignal<Row>(table.row("j1") as Row);
    const live = createRoot(() => createRequest(api, row, { isVisible: () => true, isConnected: () => true }));
    await settle();

    table.load([job("j2", { state: "paused" })]);
    setRow(table.row("j2") as Row);
    await settle();
    answers.get("j1")?.(FIRST);
    await settle();
    expect(live.request()).toBeUndefined();
    expect(live.isLoaded()).toBe(false);

    answers.get("j2")?.(SECOND);
    await settle();
    expect(live.request()).toEqual(SECOND);
  });
});
