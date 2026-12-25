// P-122: a job action whose connection closed before the engine answered
// is a warning that it may or may not have been done, with no retry; a real
// failure keeps today's words.

import { describe, expect, it } from "vitest";

import { ToastQueue } from "../components/toasts";
import { EngineError, LinkError } from "../engine/errors";
import { EngineApi, type JobState, type JobView } from "../engine/rpc.gen";
import type { EngineTransport } from "../engine/transport";
import { commandRunner, resumeAllRunner } from "./failure";
import { planRemoval } from "./removal";
import { removalRunner, sendMove } from "./runners";
import type { Row } from "./table";

const lost = () => new LinkError({ kind: "closed", cause: "reset", outcome: "unknown" }, { generation: 1, isStale: false });

function engineThat(error: unknown): EngineApi {
  return new EngineApi({ call: () => Promise.reject(error) } as unknown as EngineTransport);
}

const NAMES: Record<string, string> = { a: "a.zip", b: "b.iso" };
const nameOf = (id: string) => NAMES[id];
/** Lets the runners' promise chains finish, with no timer. */
const settled = async () => {
  for (let turn = 0; turn < 10; turn += 1) {
    await Promise.resolve();
  }
};
const shown = (queue: ToastQueue) => queue.items.map(({ message, severity, action }) => ({ message, severity, action }));
const warning = (message: string) => ({ message, severity: "warning", action: undefined });
const OPENING = "Bitwire lost its connection to the engine before hearing back, so";
/** How a message sets an argument apart as its own direction run. */
const isolated = (value: string) => `\u2068${value}\u2069`;

describe("a job action whose outcome is unknown", () => {
  it("names the one download, or counts several, in a warning with no retry", async () => {
    const queue = new ToastQueue();
    commandRunner(engineThat(lost()), queue, nameOf)("pause", ["a"]);
    commandRunner(engineThat(lost()), queue, nameOf)("resume", ["a", "b"]);
    commandRunner(engineThat(lost()), queue, nameOf)("retry", ["b"]);
    await settled();

    expect(shown(queue)).toEqual([
      warning(`${OPENING} ${isolated("a.zip")} may or may not have been paused. Check it once Bitwire reconnects.`),
      warning(`${OPENING} ${isolated("2")} downloads may or may not have been resumed. Check it once Bitwire reconnects.`),
      warning(`${OPENING} ${isolated("b.iso")} may or may not have been retried. Check it once Bitwire reconnects.`),
    ]);
  });

  it("says a move or a removal may or may not have been done", async () => {
    const queue = new ToastQueue();
    await sendMove(engineThat(lost()), { ids: ["a", "b"], to: "top" }, { queue, nameOf });
    const rows: Row[] = [{ job: { id: "b", name: "b.iso", state: "complete" as JobState } as JobView, speed: 0, connections: 0, revision: 0 }];
    await removalRunner(engineThat(lost()), queue)(planRemoval(rows), new Set(["trash"]));

    expect(shown(queue)).toEqual([
      warning(`${OPENING} ${isolated("2")} downloads may or may not have been moved. Check it once Bitwire reconnects.`),
      warning(`${OPENING} ${isolated("b.iso")} may or may not have been removed. Check it once Bitwire reconnects.`),
    ]);
  });

  it("says a re-download may or may not have been done (P2)", async () => {
    const queue = new ToastQueue();
    commandRunner(engineThat(lost()), queue, nameOf)("restart", ["a"]);
    commandRunner(engineThat(lost()), queue, nameOf)("restart", ["a", "b"]);
    await settled();

    expect(shown(queue)).toEqual([
      warning(`${OPENING} ${isolated("a.zip")} may or may not have been re-downloaded. Check it once Bitwire reconnects.`),
      warning(`${OPENING} ${isolated("2")} downloads may or may not have been re-downloaded. Check it once Bitwire reconnects.`),
    ]);
  });

  it("says only that it can't tell when the action has no words of its own or names no download", async () => {
    const queue = new ToastQueue();
    commandRunner(engineThat(lost()), queue)("pause", ["a"]);
    resumeAllRunner(engineThat(lost()), queue)();
    await settled();

    const cannotTell = warning(`${OPENING} it can't tell whether that worked. Check once it reconnects.`);
    expect(shown(queue)).toEqual([cannotTell, cannotTell]);
  });

  it("keeps today's failure when the engine answered with an error", async () => {
    const queue = new ToastQueue();
    commandRunner(engineThat(new EngineError({ code: 1104, message: "no such job" })), queue, nameOf)("pause", ["a"]);
    await settled();

    expect(shown(queue)).toEqual([{ message: "Bitwire couldn't pause the download: no such job", severity: undefined, action: undefined }]);
  });
});
