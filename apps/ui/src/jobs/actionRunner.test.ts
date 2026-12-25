import { describe, expect, it } from "vitest";

import { toasts, ToastQueue } from "../components/toasts";
import { EngineApi } from "../engine/rpc.gen";
import type { EngineTransport } from "../engine/transport";
import { actionRunner, whileConnected } from "./hooks";
import { moveRunner } from "./runners";

interface Call {
  method: string;
  params: unknown;
}

function setup(answer: () => Promise<unknown> = () => Promise.resolve({ jobs: [] })) {
  const calls: Call[] = [];
  const transport = {
    call: (method: string, params: unknown) => {
      calls.push({ method, params });
      return answer();
    },
  } as unknown as EngineTransport;
  const asked: string[] = [];
  const handlers = {
    remove: (ids: string[]) => asked.push(`remove ${ids.join()}`),
    redownload: (ids: string[]) => asked.push(`redownload ${ids.join()}`),
    edit: (ids: string[]) => asked.push(`edit ${ids.join()}`),
    addChecksum: (ids: string[]) => asked.push(`addChecksum ${ids.join()}`),
    copy: (ids: string[]) => asked.push(`copy ${ids.join()}`),
    files: (action: string, ids: string[]) => asked.push(`${action} ${ids.join()}`),
  };
  const run = actionRunner(new EngineApi(transport), handlers);
  return { calls, asked, run };
}

describe("actionRunner", () => {
  it("moves to the top and bottom through job.move", () => {
    const { calls, run } = setup();
    run("moveTop", ["a", "b"]);
    run("moveBottom", ["c"]);

    expect(calls).toEqual([
      { method: "job.move", params: { ids: ["a", "b"], to: "top" } },
      { method: "job.move", params: { ids: ["c"], to: "bottom" } },
    ]);
  });

  it("moves to a queue through job.move with the queue", () => {
    const { calls, run } = setup();
    run("moveToQueue", ["a"], "q2");

    expect(calls).toEqual([{ method: "job.move", params: { ids: ["a"], queue: "q2" } }]);
  });

  it("hands Edit, Add checksum, and Copy URL to the window and sends the engine nothing", () => {
    const { calls, asked, run } = setup();
    run("edit", ["a"]);
    run("addChecksum", ["a"]);
    run("copy", ["a", "b"]);

    expect(asked).toEqual(["edit a", "addChecksum a", "copy a,b"]);
    expect(calls).toEqual([]);
  });

  it("tells the person the selection is too large, and asks for nothing, when more than 1,000 jobs are given to an action that reads them", () => {
    toasts.items.forEach((toast) => toasts.dismiss(toast.id));
    const { calls, asked, run } = setup();
    const ids = Array.from({ length: 1001 }, (_, index) => `j${index}`);
    for (const action of ["edit", "copy", "restart"] as const) {
      run(action, ids);
    }

    expect([calls, asked]).toEqual([[], []]);
    expect(toasts.items.map((toast) => toast.message)).toEqual(["Select at most 1,000 downloads for this.", "Select at most 1,000 downloads for this.", "Select at most 1,000 downloads for this."]);
  });

  it("does nothing for no jobs", () => {
    const { calls, asked, run } = setup();
    run("moveTop", []);
    run("edit", []);

    expect([calls, asked]).toEqual([[], []]);
  });
});

describe("whileConnected", () => {
  it("lets Copy URL through but stops the engine actions while disconnected", () => {
    const { calls, asked, run } = setup();
    const guarded = whileConnected(() => true, run);
    for (const action of ["moveTop", "moveBottom", "edit"] as const) {
      guarded(action, ["a"]);
    }
    guarded("moveToQueue", ["a"], "q2");
    guarded("copy", ["a"]);

    expect(calls).toEqual([]);
    expect(asked).toEqual(["copy a"]);
  });

  it("runs the engine actions while connected", () => {
    const { calls, run } = setup();
    whileConnected(() => false, run)("moveTop", ["a"]);

    expect(calls).toHaveLength(1);
  });
});

describe("moveRunner", () => {
  it("names the reason in a toast when the engine refuses", async () => {
    const queue = new ToastQueue();
    const api = new EngineApi({ call: () => Promise.reject(new Error("no such queue")) } as unknown as EngineTransport);
    await moveRunner(api, { queue })("moveToQueue", ["a", "b"], "gone");

    expect(queue.items.map((toast) => toast.message)).toEqual(["Bitwire couldn't move 2 downloads: no such queue"]);
  });
});
