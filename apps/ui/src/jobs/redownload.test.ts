import { describe, expect, it } from "vitest";

import { EngineApi, type JobState, type JobView } from "../engine/rpc.gen";
import type { EngineTransport } from "../engine/transport";
import { actionRunner, createRedownload } from "./hooks";
import { redownloadDialog } from "./redownload";
import type { Shell } from "../shell";
import type { WithRows } from "./selectedRows";
import type { Row } from "./table";

function row(id: string, completedBytes: number): Row {
  return { job: { id, name: `${id}.zip`, state: "failed" as JobState, completedBytes } as JobView, speed: 0, connections: 0, revision: 0 };
}

describe("redownloadDialog", () => {
  it("names the job and the bytes that will be discarded", () => {
    expect(redownloadDialog([row("a", 2_000_000)], 1000)).toEqual({
      title: "Download a.zip again?",
      body: "The 2.0 MB already downloaded will be discarded.",
      keep: "Keep",
      confirm: "Download again",
    });
  });

  it("counts the downloads and adds up their bytes for several jobs", () => {
    const dialog = redownloadDialog([row("a", 1_000_000), row("b", 2_000_000)], 1000);

    expect(dialog.title).toBe("Download 2 downloads again?");
    expect(dialog.body).toBe("The 3.0 MB already downloaded will be discarded.");
  });
});

function setup() {
  const calls: { method: string; params: unknown }[] = [];
  const transport = { call: (method: string, params: unknown) => (calls.push({ method, params }), Promise.resolve({ jobs: [] })) } as unknown as EngineTransport;
  const api = new EngineApi(transport);
  const held = new Map([row("a", 5), row("b", 7)].map((one) => [one.job.id, one]));
  const withRows: WithRows = (ids, run) => run(ids.flatMap((id) => held.get(id) ?? []));
  return { api, withRows, calls };
}

describe("the re-download question", () => {
  it("sends nothing until it is confirmed", () => {
    const { api, withRows, calls } = setup();
    const redownload = createRedownload(api, withRows);
    redownload.ask(["a", "b"]);

    expect(redownload.rows()?.map((one) => one.job.id)).toEqual(["a", "b"]);
    expect(calls).toEqual([]);

    redownload.confirm(redownload.rows() ?? []);
    expect(calls).toEqual([{ method: "job.retry", params: { ids: ["a", "b"], isRestart: true } }]);
  });

  it("sends nothing when it is dismissed", () => {
    const { api, withRows, calls } = setup();
    const redownload = createRedownload(api, withRows);
    redownload.ask(["a"]);
    redownload.close();

    expect(redownload.rows()).toBeNull();
    expect(calls).toEqual([]);
  });

  it("asks for every entry point that runs the restart action, and leaves retry alone", () => {
    const { api, calls } = setup();
    const asked: string[][] = [];
    const run = actionRunner(api, {} as Shell, { remove: () => undefined, redownload: (ids) => asked.push(ids), edit: () => undefined, addChecksum: () => undefined, copy: () => undefined });
    run("restart", ["a"]);
    run("retry", ["b"]);

    expect(asked).toEqual([["a"]]);
    expect(calls.map((call) => call.params)).toEqual([{ ids: ["b"] }]);
  });
});
