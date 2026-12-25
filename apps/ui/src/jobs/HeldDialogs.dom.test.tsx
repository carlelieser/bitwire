// The job Remove and Re-download questions (P-101 a, P-125 item 2, #577
// item 1): each stays open while the engine is asked, closes when it accepts,
// and shows a refusal inside with the focus on Keep.

import { render, screen, within } from "@solidjs/testing-library";
import { afterEach, describe, expect, it, vi } from "vitest";

import { EngineApi, type JobView } from "../engine/rpc.gen";
import { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";
import { FakeTransport } from "../preview/transport";
import { holdCalls } from "../testing/categoriesSection";
import { useBrowserFocus } from "../testing/browserFocus";
import { person } from "../testing/user";
import { createRedownload, createRemoval } from "./hooks";
import { RedownloadDialog } from "./RedownloadDialog";
import { RemoveDialog } from "./RemoveDialog";
import { JobTable } from "./table";

useBrowserFocus();
afterEach(() => void vi.restoreAllMocks());

const NOW = 1_800_000_000;
const dialog = () => screen.queryByRole("alertdialog");
const button = (name: string) => within(screen.getByRole("alertdialog")).getByRole("button", { name }) as HTMLButtonElement;
const LEFT = new Error("The engine left.");
const flush = () => vi.advanceTimersByTimeAsync(0);

interface Held {
  method: "jobRemove" | "jobRetry";
  confirm: string;
  busy: string;
  /** The safe button, when it is not "Keep". */
  keep?: string;
  /** Opens the question over a finished download. */
  open: (api: EngineApi, table: JobTable, focusList: () => void) => Promise<void>;
}

const HELD: Record<string, Held> = {
  "Remove": {
    method: "jobRemove",
    confirm: "Remove",
    busy: "Removing…",
    open: async (api, table, focusList) => {
      const removal = createRemoval(api, table);
      render(() => <RemoveDialog removal={removal} sizeBase={1000} focusList={focusList} />);
      removal.ask([finished(table).id]);
      await flush();
    },
  },
  "Cancel": {
    method: "jobRemove",
    confirm: "Cancel download",
    busy: "Canceling…",
    keep: "Keep downloading",
    open: async (api, table, focusList) => {
      const removal = createRemoval(api, table);
      render(() => <RemoveDialog removal={removal} sizeBase={1000} focusList={focusList} />);
      removal.ask([unfinished(table).id]);
      await flush();
    },
  },
  "Re-download": {
    method: "jobRetry",
    confirm: "Download again",
    busy: "Re-downloading…",
    open: async (api, table, focusList) => {
      const redownload = createRedownload(api);
      render(() => <RedownloadDialog redownload={redownload} sizeBase={1000} focusList={focusList} />);
      await redownload.ask([finished(table).id]);
      await flush();
    },
  },
};

function finished(table: JobTable): JobView {
  const job = table.ids().map((id) => table.row(id)?.job).find((candidate) => candidate?.state === "complete");
  if (job === undefined) {
    throw new Error("The scenario has no finished download.");
  }
  return job;
}

function unfinished(table: JobTable): JobView {
  const job = table.ids().map((id) => table.row(id)?.job).find((candidate) => candidate?.state === "active");
  if (job === undefined) {
    throw new Error("The scenario has no running download.");
  }
  return job;
}

async function pressed(name: string) {
  const held = HELD[name] as Held;
  const engine = new FakeEngine(SCENARIOS.all, NOW);
  const transport = new FakeTransport(engine, { kind: "up" });
  await transport.connect();
  const api = new EngineApi(transport);
  const table = new JobTable();
  table.load((await engine.jobList({})).jobs);
  const calls = holdCalls(engine, held.method);
  const list = document.body.appendChild(document.createElement("div"));
  list.tabIndex = 0;
  const user = person();
  const opener = document.body.appendChild(document.createElement("button"));
  opener.focus();
  await held.open(api, table, () => list.focus());
  opener.remove();
  await user.click(button(held.confirm));
  return { user, calls, held, list };
}

describe.each(Object.keys(HELD))("%s, while the engine is asked", (name) => {
  it("stays open, with the pressed button busy and still focused, and Keep off", async () => {
    const { user, calls, held } = await pressed(name);

    const busy = button(held.busy);
    expect(dialog()).not.toBeNull();
    expect(document.activeElement).toBe(busy);
    expect(busy.getAttribute("aria-busy")).toBe("true");
    expect(button(held.keep ?? "Keep").disabled).toBe(true);
    await user.click(busy);
    expect(calls.asked).toHaveLength(1);
  });

  it("does nothing on Esc", async () => {
    const { user } = await pressed(name);

    await user.keyboard("{Escape}");

    expect(dialog()).not.toBeNull();
  });

  it("closes when the engine accepts, and the focus goes to the list, as the row it was opened from is gone", async () => {
    const { calls, list } = await pressed(name);

    calls.answer(0);
    await flush();

    expect(dialog()).toBeNull();
    expect(document.activeElement).toBe(list);
  });

  it("shows a refusal inside, with the focus on Keep, and can be pressed again", async () => {
    const { calls, held, user } = await pressed(name);

    calls.refuse(0, LEFT);
    await flush();

    expect(within(screen.getByRole("alertdialog")).getByRole("alert").textContent).toContain("The engine left.");
    expect(document.activeElement).toBe(button(held.keep ?? "Keep"));
    expect(button(held.confirm).getAttribute("aria-busy")).not.toBe("true");
    await user.click(button(held.confirm));
    expect(calls.asked).toHaveLength(2);
  });
});
