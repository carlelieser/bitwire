import { createRoot, createSignal } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { EngineApi, type JobView, type RequestView } from "../engine/rpc.gen";
import { refused } from "../preview/refusals";
import { JobTable, type Row } from "../jobs/table";
import { job } from "../sidebar/fixtures";
import { createRequest } from "./requestLive";
import { RETRY_FIRST_MS } from "./retry";

const FIRST: RequestView = { headerNames: ["Authorization"] };
const SECOND: RequestView = { cookies: { count: 1, names: ["session"] } };

/** An engine holding `views` by job id, whose keychain is locked while `isLocked` is set. */
function engine(views: Record<string, RequestView>, start: Start) {
  const reads: string[] = [];
  const keychain: { isLocked: boolean; detail?: Detail } = { isLocked: start.isLocked === true, ...(start.detail === undefined ? {} : { detail: start.detail }) };
  const api = new EngineApi({
    call: (_method, params) => {
      const { id } = params as { id: string };
      reads.push(id);
      if (!keychain.isLocked) {
        return Promise.resolve({ request: views[id] ?? {} });
      }
      const { detail } = keychain;
      return Promise.reject(detail === undefined ? new Error("locked") : refused({ kind: "storage", error: { kind: "storage", detail } }, "the credential store could not be reached"));
    },
  });
  return { api, reads, keychain };
}

type Detail = "credentials_unavailable" | "credentials_unreadable";

interface Start {
  isLocked?: boolean;
  detail?: Detail;
  isHidden?: boolean;
  isAway?: boolean;
}

/** A job table the tab's row comes from, as in the window: events change it, progress included. */
function harness(views: Record<string, RequestView>, first: JobView = job("j1", { state: "paused" }), start: Start = {}) {
  const fake = engine(views, start);
  const table = new JobTable();
  table.load([first]);
  return createRoot((dispose) => {
    const [row, setRow] = createSignal<Row>(table.row(first.id) as Row);
    const [isVisible, setVisible] = createSignal(start.isHidden !== true);
    const [isConnected, setConnected] = createSignal(start.isAway !== true);
    const live = createRequest(fake.api, row, { isVisible, isConnected });
    const select = (next: JobView) => {
      table.load([next]);
      setRow(table.row(next.id) as Row);
    };
    const receive = (method: string, params: Record<string, unknown>) => {
      table.apply({ method, params: { seq: 1, ...params } });
      setRow(table.row(row().job.id) as Row);
    };
    return { ...fake, live, dispose, select, receive, setVisible, setConnected, job: () => row().job };
  });
}

const progress = (completedBytes: number) => ({ jobs: [{ id: "j1", completedBytes, bytesPerSecond: 1000, connections: 2 }] });

const settle = () => vi.advanceTimersByTimeAsync(0);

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

    fake.receive("job.state", { id: "j1", previous: "paused", job: job("j1", { state: "queued" }) });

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
    fake.receive("job.state", { id: "j1", previous: "paused", job: job("j1", { state: "queued" }) });
    await settle();
    expect(fake.reads).toEqual(["j1"]);

    fake.setVisible(true);
    await settle();

    expect(fake.reads).toEqual(["j1", "j1"]);
    fake.dispose();
  });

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
