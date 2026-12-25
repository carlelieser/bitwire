// The queue Delete question (P-101 a, P-125 item 2, #577 item 1): it stays open
// while the engine is asked, closes when it accepts, with the focus on the
// default queue that took the jobs, and shows a refusal inside with the focus
// on Keep.

import { render, screen, within } from "@solidjs/testing-library";
import { createRoot } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";

import { LinkError } from "../engine/errors";
import { EngineApi } from "../engine/rpc.gen";
import { FakeEngine } from "../preview/engine";
import { sampleQueues } from "../preview/queues";
import { SCENARIOS } from "../preview/scenario";
import { FakeTransport } from "../preview/transport";
import { holdCalls } from "../testing/categoriesSection";
import { useBrowserFocus } from "../testing/browserFocus";
import { person } from "../testing/user";
import { createQueueControls } from "./queueControls";
import { QueueDialogs } from "./QueueDialogs";
import type { SidebarState } from "./state";

useBrowserFocus();
afterEach(() => void vi.restoreAllMocks());

const dialog = () => screen.queryByRole("alertdialog");
const button = (name: string) => within(screen.getByRole("alertdialog")).getByRole("button", { name }) as HTMLButtonElement;
const flush = () => vi.advanceTimersByTimeAsync(0);
const queues = sampleQueues();
const doomed = queues.find((queue) => queue.id === "q-work");

async function pressed() {
  const engine = new FakeEngine(SCENARIOS.all, 1_800_000_000);
  const transport = new FakeTransport(engine, { kind: "up" });
  await transport.connect();
  const api = new EngineApi(transport);
  const state = { queues: () => queues, counts: () => null } as unknown as SidebarState;
  const controls = createRoot(() => createQueueControls(api, state));
  const calls = holdCalls(engine, "queueRemove");
  render(() => (
    <>
      <nav class="sidebar">
        {queues.map((queue) => (
          <button type="button" data-queue-id={queue.id}>
            {queue.name}
          </button>
        ))}
      </nav>
      <QueueDialogs state={state} controls={controls} chooseFolder={async () => null} />
    </>
  ));
  const opener = document.querySelector<HTMLElement>('[data-queue-id="q-work"]');
  opener?.focus();
  controls.setDeleting(doomed ?? null);
  await flush();
  const user = person();
  await user.click(button("Delete queue"));
  return { user, calls, defaultQueue: document.querySelector<HTMLElement>('[data-queue-id="q-default"]') };
}

describe("Delete queue, while the engine is asked", () => {
  it("stays open, with the pressed button busy and still focused, and Keep off", async () => {
    const { user, calls } = await pressed();

    const busy = button("Deleting…");
    expect(dialog()).not.toBeNull();
    expect(document.activeElement).toBe(busy);
    expect(busy.getAttribute("aria-busy")).toBe("true");
    expect(button("Keep").disabled).toBe(true);
    await user.click(busy);
    expect(calls.asked).toHaveLength(1);
  });

  it("does nothing on Esc", async () => {
    const { user } = await pressed();

    await user.keyboard("{Escape}");

    expect(dialog()).not.toBeNull();
  });

  it("closes when the engine accepts, and the focus goes to the default queue, which took the jobs", async () => {
    const { calls, defaultQueue } = await pressed();

    calls.answer(0);
    await flush();

    expect(dialog()).toBeNull();
    expect(document.activeElement).toBe(defaultQueue);
  });

  it("names the queue in a warning when the connection closed before the engine answered (P-150)", async () => {
    const { calls } = await pressed();

    calls.refuse(0, new LinkError({ kind: "closed", cause: "reset", outcome: "unknown" }, { generation: 1, isStale: false }));
    await flush();

    const status = within(screen.getByRole("alertdialog")).getByRole("status");
    expect(status.textContent).toBe("Bitwire lost its connection to the engine before hearing back, so the queue Work may or may not have been deleted. Check it once Bitwire reconnects.");
    expect(status.closest("[data-severity]")?.getAttribute("data-severity")).toBe("warning");
    expect(document.activeElement).toBe(button("Keep"));
  });

  it("shows a refusal inside, with the focus on Keep, and can be pressed again", async () => {
    const { calls, user } = await pressed();

    calls.refuse(0, new Error("The engine left."));
    await flush();

    expect(within(screen.getByRole("alertdialog")).getByRole("alert").textContent).toContain("The engine left.");
    expect(document.activeElement).toBe(button("Keep"));
    expect(button("Delete queue").getAttribute("aria-busy")).not.toBe("true");
    await user.click(button("Delete queue"));
    expect(calls.asked).toHaveLength(2);
  });
});
