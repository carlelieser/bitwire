// What the main window keeps open across a reconnect to the engine, what it
// reads again, and the one case that tears it down (P-147, FEATURES F-5.1
// "Engine connection").

import { fireEvent, screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import type { QueueView } from "../engine/rpc.gen";
import { RECONNECT_DELAYS_MS } from "../engine/reconnect";
import type { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow, redrawn } from "../testing/mainWindow";
import { person, settle, settleReads } from "../testing/user";

const LINK = "https://files.example/kept-across-a-reconnect.iso";
const links = () => screen.queryByRole("textbox", { name: "Links" }) as HTMLTextAreaElement | null;
const grid = () => screen.queryByRole("grid", { name: "Downloads" });
const firstRow = () => grid()?.querySelectorAll<HTMLElement>("[role=row]")[1] as HTMLElement;

/** The engine's calls of `method` from now on, counted. */
function counted(engine: FakeEngine, method: "jobProbe" | "jobCheckDuplicates") {
  const calls = { count: 0 };
  const call = engine[method].bind(engine) as (params: never) => Promise<never>;
  Object.assign(engine, { [method]: (params: never) => ((calls.count += 1), call(params)) });
  return calls;
}

async function reconnected(reconnect: () => Promise<void>) {
  await reconnect();
  await settleReads();
  await redrawn();
}

/** The add dialog open, with `text` typed and checked. */
async function typed(showAdd: () => void, text: string) {
  showAdd();
  await settleReads();
  fireEvent.input(links() as HTMLTextAreaElement, { target: { value: text } });
  await vi.advanceTimersByTimeAsync(300);
  await settleReads();
}

describe("the main window across a reconnect", () => {
  it("keeps the add dialog open with what was typed, and asks the engine about its rows again", async () => {
    const { engine, reconnect, showAdd } = await mountMainWindow(SCENARIOS.all);
    const probes = counted(engine, "jobProbe");
    const checks = counted(engine, "jobCheckDuplicates");
    await typed(showAdd, LINK);
    const [probed, checked] = [probes.count, checks.count];

    await reconnected(reconnect);

    expect(links()?.value).toBe(LINK);
    expect(probes.count).toBe(probed + 1);
    expect(checks.count).toBe(checked + 1);
  });

  it("keeps the palette open on its search", async () => {
    const { reconnect } = await mountMainWindow(SCENARIOS.all);
    const user = person();
    await user.keyboard("{Control>}k{/Control}");
    settle();
    await user.keyboard("zzqq");

    await reconnected(reconnect);

    expect((screen.getByRole("combobox", { name: "Command palette" }) as HTMLInputElement).value).toBe("zzqq");
  });

  it("keeps an open confirmation open", async () => {
    const { reconnect } = await mountMainWindow(SCENARIOS.all);
    const user = person();
    await user.click(firstRow());
    await user.keyboard("{Delete}");
    const question = screen.getByRole("alertdialog");

    await reconnected(reconnect);

    expect(screen.getByRole("alertdialog")).toBe(question);
  });

  it("reads the queues, the categories and the speed limit again from the engine", async () => {
    const { engine, reconnect } = await mountMainWindow(SCENARIOS.all);
    const queues = engine.queueList.bind(engine);
    const settings = engine.settingsGet.bind(engine);
    const added: QueueView = { ...(await queues()).queues[0], id: "while-away", name: "Made while away", isDefault: false } as QueueView;
    engine.queueList = async () => ({ queues: [...(await queues()).queues, added] });
    engine.settingsGet = async () => {
      const read = await settings();
      return { ...read, "limits.download": "3 MB/s", "categories.user": [...read["categories.user"], { id: "away", name: "Named while away", extensions: ["away"] }] };
    };

    await reconnected(reconnect);

    expect(screen.getByText("Made while away")).toBeTruthy();
    expect(screen.getByText("Named while away")).toBeTruthy();
    expect(screen.getByText(/^Speed limit: 3/)).toBeTruthy();
  });
});

describe("an add the dropped connection left unanswered", () => {
  it("is not sent again, says it may or may not have been made, keeps the dialog's text, and the check asked again finds the download it made", async () => {
    const drops = { ...SCENARIOS.all, connection: { kind: "drops", afterMs: 5_000, recoversOn: 1, holdsChanges: true } } as const;
    const { engine, showAdd } = await mountMainWindow(drops);
    const checks = counted(engine, "jobCheckDuplicates");
    await typed(showAdd, LINK);
    await person().click(screen.getByRole("button", { name: "Download" }));
    await engine.jobAdd({ inputs: [LINK] });
    const asked = checks.count;

    await vi.advanceTimersByTimeAsync(5_000);
    await settleReads();
    expect(screen.getByText(/may or may not have been added/)).toBeTruthy();
    await vi.advanceTimersByTimeAsync(RECONNECT_DELAYS_MS[0] ?? 0);
    await settleReads();
    await redrawn();

    expect(links()?.value).toBe(LINK);
    expect(checks.count).toBe(asked + 1);
    expect(screen.getByText(/^Already in downloads \(/)).toBeTruthy();
  });
});

describe("a reconnect that ends in Start failed", () => {
  it("is the one case that takes the window down, for the Start failed screen", async () => {
    const failing = { ...SCENARIOS.all, connection: { kind: "drops", afterMs: 1_000 } } as const;
    await mountMainWindow(failing);
    expect(grid()).not.toBeNull();

    await vi.advanceTimersByTimeAsync(1_100 + RECONNECT_DELAYS_MS.reduce((sum, delay) => sum + delay, 0));

    expect(screen.getByRole("heading", { level: 1, name: "Bitwire couldn't start the engine." })).toBeTruthy();
    expect(grid()).toBeNull();
  });
});
