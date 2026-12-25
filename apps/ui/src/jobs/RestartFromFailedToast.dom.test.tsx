// The toast a job removal of unknown outcome gives, across a restart from Start
// failed (P-163, P-122): one showing, or waiting for room, when Start failed
// appeared shows again once, for its full five seconds, when the main view
// returns; one whose five seconds had run out is not repeated.

import { fireEvent, screen, within } from "@solidjs/testing-library";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { TOAST_MS, toasts } from "../components/toasts";
import { RECONNECT_DELAYS_MS } from "../engine/reconnect";
import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow, redrawn } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";

const DROPS_AFTER_MS = 5_000;
const RECONNECTING_MS = RECONNECT_DELAYS_MS.reduce((sum, delay) => sum + delay, 0);
const grid = () => screen.queryByRole("grid", { name: "Downloads" });
const firstRow = () => grid()?.querySelectorAll<HTMLElement>("[role=row]")[1] as HTMLElement;
const failedScreen = () => screen.queryByRole("heading", { level: 1, name: "Bitwire couldn't start the engine." });
/** The toast as the person sees it: the window under Start failed has its own copy of the stack, hidden. */
const warning = () => screen.queryAllByText(/may or may not have been (removed|cancelled)/).find((toast) => toast.closest("[hidden]") === null) ?? null;

/** A removal confirmed while the engine is asked and the connection drops: the warning toast shows at the drop. */
async function removalLost() {
  await mountMainWindow({ ...SCENARIOS.all, connection: { kind: "drops", afterMs: DROPS_AFTER_MS, holdsChanges: true } });
  const user = person();
  await user.click(firstRow());
  await user.keyboard("{Delete}");
  await user.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: /^(Remove|Cancel download)$/ }));
  await vi.advanceTimersByTimeAsync(DROPS_AFTER_MS);
  await settleReads();
  expect(warning()).not.toBeNull();
  return user;
}

async function toStartFailed(at: number) {
  await vi.advanceTimersByTimeAsync(at);
  await settleReads();
  expect(failedScreen()).not.toBeNull();
}

async function restarted() {
  fireEvent.click(screen.getByRole("button", { name: "Restart engine" }));
  await settleReads();
  await redrawn();
  expect(failedScreen()).toBeNull();
}

describe("a removal's unknown-outcome toast across a restart from Start failed", () => {
  /** The window's one stack outlives a test. */
  beforeEach(() => toasts.items.forEach((toast) => toasts.dismiss(toast.id)));

  it("shows again once, for its full five seconds, when it was showing as Start failed appeared", async () => {
    const user = await removalLost();
    await user.hover(warning() as HTMLElement);
    await toStartFailed(RECONNECTING_MS);
    await restarted();

    expect(warning()).not.toBeNull();
    await vi.advanceTimersByTimeAsync(TOAST_MS - 1_000);
    expect(warning()).not.toBeNull();
    await vi.advanceTimersByTimeAsync(1_000);
    expect(warning()).toBeNull();
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("is not repeated when its five seconds had run out", async () => {
    await removalLost();
    await toStartFailed(RECONNECTING_MS);
    expect(warning()).toBeNull();
    await restarted();

    expect(warning()).toBeNull();
  });
});
