import { describe, expect, it } from "vitest";

import { ToastQueue } from "../components/toasts";
import { EngineApi, type JobView } from "../engine/rpc.gen";
import { offerOrRoute } from "./flow";
import { routeToAdd } from "./quick";
import { createAddSession } from "./session";

const LINK = "https://a.example/big.iso";

function job(): JobView {
  return { id: "j1", queue: "q1", name: "big.iso", input: LINK, state: "queued", completedBytes: 0, createdAt: 0, category: "disk_images", isCategoryChosen: false, conflict: "rename" };
}

/** What the shell brings, with *Skip the add dialog* on, and the engine calls it makes. */
function receiving() {
  const calls: string[] = [];
  const api = new EngineApi({
    call: (method: string) => {
      calls.push(method);
      const answers: Record<string, unknown> = {
        "queue.list": { queues: [{ id: "q1", name: "q1", maxActive: 3, isPaused: false, isDefault: true }] },
        "job.add": { jobs: [job()] },
      };
      return Promise.resolve(answers[method]);
    },
  });
  const session = createAddSession();
  const storage = { getItem: () => null };
  const route = routeToAdd({ api, session, toasts: new ToastQueue(), storage, isSkipping: () => true });
  return { receive: offerOrRoute(session, route), session, calls };
}

describe("what the shell brings with Skip the add dialog on", () => {
  it("opens the dialog with a start's link and adds nothing, since another program chose it", async () => {
    const { receive, session, calls } = receiving();

    await receive(LINK, true);

    expect(session.initial()).toBe(LINK);
    expect(calls).toEqual([]);
  });

  it("adds a link dropped on the Dock icon at once, as before", async () => {
    const { receive, session, calls } = receiving();

    await receive(LINK, false);

    expect(session.isOpen()).toBe(false);
    expect(calls).toEqual(["queue.list", "job.add"]);
  });
});
