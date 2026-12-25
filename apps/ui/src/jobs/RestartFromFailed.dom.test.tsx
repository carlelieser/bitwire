// What the main window keeps across a restart from Start failed (P-159, FEATURES
// F-5.1 "Engine connection"): the window is covered while it shows and is not
// taken down, so the add dialog and the list come back as they were. An open
// question closes, and one held while the engine was asked says what may have
// happened first.

import { fireEvent, screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { RECONNECT_DELAYS_MS } from "../engine/reconnect";
import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow, redrawn } from "../testing/mainWindow";
import { person, settle, settleReads } from "../testing/user";

const LINK = "https://files.example/kept-across-start-failed.iso";
const DROPS_AFTER_MS = 5_000;
const links = () => screen.queryByRole("textbox", { name: "Links" }) as HTMLTextAreaElement | null;
const grid = () => screen.queryByRole("grid", { name: "Downloads" });
const firstRow = () => grid()?.querySelectorAll<HTMLElement>("[role=row]")[1] as HTMLElement;
const viewport = () => grid()?.querySelector(".job-viewport") as HTMLElement;
const advanced = () => screen.getByRole("button", { name: /Advanced/ });
const amount = () => screen.getByLabelText("Speed limit, amount") as HTMLInputElement;
const failedScreen = () => screen.queryByRole("heading", { level: 1, name: "Bitwire couldn't start the engine." });

const failing = (scenario: typeof SCENARIOS.all, holdsChanges = false) => ({ ...scenario, connection: { kind: "drops", afterMs: DROPS_AFTER_MS, holdsChanges } }) as const;

/** The engine goes away and every reconnect fails. */
async function toStartFailed() {
  await vi.advanceTimersByTimeAsync(DROPS_AFTER_MS + RECONNECT_DELAYS_MS.reduce((sum, delay) => sum + delay, 0) + 100);
  await settleReads();
  expect(failedScreen()).not.toBeNull();
}

/** Restart engine pressed on the Start failed screen, and the engine answers. */
async function restarted() {
  fireEvent.click(screen.getByRole("button", { name: "Restart engine" }));
  await settleReads();
  await redrawn();
  expect(failedScreen()).toBeNull();
}

async function typedWithOptions(showAdd: () => void) {
  showAdd();
  await settleReads();
  fireEvent.input(links() as HTMLTextAreaElement, { target: { value: LINK } });
  await vi.advanceTimersByTimeAsync(300);
  await settleReads();
  const user = person();
  await user.click(advanced());
  await user.click(screen.getByRole("switch", { name: "Speed limit" }));
  await user.clear(amount());
  await user.type(amount(), "5");
}

describe("the add dialog across a restart from Start failed", () => {
  it("comes back with its links and options as they were, and is not shown under the Start failed screen", async () => {
    const { showAdd } = await mountMainWindow(failing(SCENARIOS["request-options"]));
    await typedWithOptions(showAdd);

    await toStartFailed();
    expect(links()).toBeNull();
    await restarted();

    expect(links()?.value).toBe(LINK);
    expect(amount().value).toBe("5");
  });
});

describe("the list across a restart from Start failed", () => {
  it("keeps the rows it drew, its scroll and its detail pane tab", async () => {
    await mountMainWindow(failing(SCENARIOS.all));
    const user = person();
    await user.click(firstRow());
    await user.click(screen.getByRole("tab", { name: "Log" }));
    viewport().scrollTop = 40;
    const row = firstRow();

    await toStartFailed();
    await restarted();

    expect(firstRow()).toBe(row);
    expect(viewport().scrollTop).toBe(40);
    expect(screen.getByRole("tab", { name: "Log" }).getAttribute("aria-selected")).toBe("true");
  });
});

describe("an open question across a restart from Start failed", () => {
  it("is closed, and what was behind it is as the person left it", async () => {
    await mountMainWindow(failing(SCENARIOS.all));
    const user = person();
    await user.click(firstRow());
    viewport().scrollTop = 40;
    await user.keyboard("{Delete}");
    expect(screen.getByRole("alertdialog")).toBeTruthy();

    await toStartFailed();
    expect(screen.queryByRole("alertdialog")).toBeNull();
    await restarted();
    settle();

    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(viewport().scrollTop).toBe(40);
  });

  it("stays, with what the engine may have done, when it was held while the engine was asked", async () => {
    await mountMainWindow(failing(SCENARIOS.all, true));
    const user = person();
    fireEvent.contextMenu(screen.getByRole("button", { name: /^Work/ }));
    await user.click(screen.getByRole("menuitem", { name: "Delete…" }));
    await vi.advanceTimersByTimeAsync(250);
    await user.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Delete queue" }));

    await toStartFailed();
    expect(screen.queryByRole("alertdialog")).toBeNull();
    await restarted();
    settle();

    expect(within(screen.getByRole("alertdialog")).getByRole("status").textContent).toContain("the queue Work may or may not have been deleted");
  });
});
