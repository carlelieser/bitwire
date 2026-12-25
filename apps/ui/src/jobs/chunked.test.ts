import { describe, expect, it } from "vitest";

import { ToastQueue } from "../components/toasts";
import { LinkError } from "../engine/errors";
import { EngineApi, type JobState, type JobView } from "../engine/rpc.gen";
import type { EngineTransport } from "../engine/transport";
import { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";
import { handlerName } from "../preview/transport";
import { job } from "../sidebar/fixtures";
import { MAX_COMMAND_IDS } from "./chunked";
import { send } from "./commands";
import { planRemoval } from "./removal";
import { removalRunner, sendMove } from "./runners";
import type { Row } from "./table";

const NOW = 1_800_000_000;
const MANY = 300_000;

interface Call {
  method: string;
  params: { ids?: string[]; undo?: string; to?: string };
}

/** A fake engine holding `count` jobs in `state`, and the calls the client makes of it. */
function fakeWith(count: number, state: JobState) {
  const jobs = Array.from({ length: count }, (_, index) => job(`j${index + 1}`, { state, position: index }));
  const engine = new FakeEngine({ ...SCENARIOS.empty, jobs: () => ({ jobs, retrying: [], held: [] }), hasHadJobs: true }, NOW);
  const calls: Call[] = [];
  const transport = {
    call: (method: string, params: Call["params"]) => {
      calls.push({ method, params });
      const handler = Reflect.get(engine, handlerName(method)) as (params: unknown) => Promise<unknown>;
      return handler(params);
    },
  } as unknown as EngineTransport;
  const rows: Row[] = jobs.map((entry: JobView) => ({ job: entry, speed: 0, connections: 0, revision: 0 }));
  return { api: new EngineApi(transport), engine, calls, rows };
}

/** As `fakeWith`, with the `lost`-th call (from 1) lost with its connection before the engine answered. */
function losingCall(count: number, state: JobState, lost: number) {
  const fake = fakeWith(count, state);
  const transport = {
    call: (method: string, params: Call["params"]) => {
      fake.calls.push({ method, params });
      if (fake.calls.length === lost) {
        return Promise.reject(new LinkError({ kind: "closed", cause: "reset", outcome: "unknown" }, { generation: 1, isStale: false }));
      }
      const handler = Reflect.get(fake.engine, handlerName(method)) as (params: unknown) => Promise<unknown>;
      return handler(params);
    },
  } as unknown as EngineTransport;
  return { ...fake, api: new EngineApi(transport) };
}

const OPENING = "Bitwire lost its connection to the engine before hearing back, so";
const isolated = (value: string) => `\u2068${value}\u2069`;

describe("a long action whose connection closed before a run was answered (P-122, P4)", () => {
  it("counts the lost run only, and tells the runs never sent in the same toast", async () => {
    const { api, rows } = losingCall(MANY, "queued", 1);
    const queue = new ToastQueue();

    await sendMove(api, { ids: rows.map((row) => row.job.id), to: "bottom" }, { queue });

    const lost = `${OPENING} ${isolated("250,000")} downloads may or may not have been moved. Check it once Bitwire reconnects.`;
    expect(queue.items.map((toast) => [toast.message, toast.severity])).toEqual([[`${lost} ${isolated("50,000")} more weren't moved.`, "warning"]]);
  });

  it("tells a run lost after another was answered, and counts neither the done nor the lost as skipped", async () => {
    const { api, rows } = losingCall(MANY, "complete", 2);
    const queue = new ToastQueue();

    await removalRunner(api, queue)(planRemoval(rows), new Set(["trash"]));

    const warnings = queue.items.filter((toast) => toast.severity === "warning").map((toast) => toast.message);
    expect(warnings).toEqual([`${OPENING} ${isolated("50,000")} downloads may or may not have been removed. Check it once Bitwire reconnects.`]);
    expect(queue.items.some((toast) => toast.message.includes("skipped"))).toBe(false);
  });
});

describe("commands on more jobs than one call takes", () => {
  it("removes 300,000 jobs in two calls that share one Undo, which brings them all back", async () => {
    const { api, engine, calls, rows } = fakeWith(MANY, "complete");
    const queue = new ToastQueue();

    await removalRunner(api, queue)(planRemoval(rows), new Set());

    const removes = calls.filter((call) => call.method === "job.remove");
    expect(removes.map((call) => call.params.ids?.length)).toEqual([MAX_COMMAND_IDS, MANY - MAX_COMMAND_IDS]);
    expect(removes[1]?.params.undo).toBe("undo-1");
    expect(queue.items.map((toast) => toast.message)).toEqual([`Removed ${MANY} downloads.`]);
    expect((await engine.jobList({})).total).toBe(0);

    queue.items[0]?.action?.onClick();
    await new Promise((settle) => setTimeout(settle, 0));
    expect((await engine.jobList({})).total).toBe(MANY);
  });

  it("pauses 300,000 jobs in two calls and adds their counts", async () => {
    const { api, calls, rows } = fakeWith(MANY, "queued");

    const result = await send(api, { command: "pause", ids: rows.map((row) => row.job.id) });

    expect(calls.map((call) => call.params.ids?.length)).toEqual([MAX_COMMAND_IDS, MANY - MAX_COMMAND_IDS]);
    expect(result.skippedCount).toBe(0);
    expect(result.changedCount).toBe(MANY);
    expect(result.jobs).toHaveLength(1_000);
    expect(result.ids).toEqual(rows.slice(0, 100_000).map((row) => row.job.id));
  });

  it("moves the last run to the top first, so the runs keep their order", async () => {
    const calls: Call[] = [];
    const answer = { jobs: [], changedCount: 0, skippedCount: 0 };
    const transport = { call: (method: string, params: Call["params"]) => (calls.push({ method, params }), Promise.resolve(answer)) } as unknown as EngineTransport;
    const ids = Array.from({ length: MANY }, (_, index) => `j${index + 1}`);

    await sendMove(new EngineApi(transport), { ids, to: "top" }, { queue: new ToastQueue() });

    expect(calls.map((call) => call.params.ids?.[0])).toEqual([ids[MAX_COMMAND_IDS], ids[0]]);
  });
});

describe("one download the engine left as it was", () => {
  it("says why", async () => {
    const { api } = fakeWith(1, "complete");
    const queue = new ToastQueue();

    await sendMove(api, { ids: ["gone"], to: "top" }, { queue });

    expect(queue.items.map((toast) => toast.message)).toEqual(["Bitwire couldn't move the download: it is no longer in the list."]);
  });
});
