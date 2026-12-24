import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { asked, enter, field, flush, open, pick } from "../testing/keepHistorySession";

describe("the Keep history confirmation's question", () => {
  const title = () => within(asked() as HTMLElement).getByRole("heading").textContent;

  it.each([
    ["Days…", "Days to keep", "30", "Remove downloads older than 30 days from history?"],
    ["Days…", "Days to keep", "1", "Remove downloads older than 1 day from history?"],
    ["Items…", "Downloads to keep", "5", "Remove all but the last 5 downloads from history?"],
    ["Items…", "Downloads to keep", "1", "Remove all but the last download from history?"],
  ] as const)("names what %s %s %s removes", async (choice, name, text, expected) => {
    const session = await open("history-retention");
    await pick(session, choice);

    await enter(session, name, text);

    expect(title()).toBe(expected);
  });

  it("is the same when only removals still to come are asked about", async () => {
    const session = await open("history-retention-clock");
    await pick(session, "Days…");

    await enter(session, "Days to keep", "401");

    expect(title()).toBe("Remove downloads older than 401 days from history?");
  });

  it("offers Keep current setting, which is focused, and Remove from history", async () => {
    const session = await open("history-retention");
    await pick(session, "Days…");

    await enter(session, "Days to keep", "30");

    const buttons = within(asked() as HTMLElement).getAllByRole("button").map((button) => button.textContent);
    expect(buttons).toEqual(["Keep current setting", "Remove from history"]);
    expect(document.activeElement?.textContent).toBe("Keep current setting");
  });
});

describe("the Keep history confirmation while the engine watches the clock", () => {
  it("adds a second sentence for what goes once the clock is confirmed", async () => {
    const session = await open("history-retention-clock");
    await pick(session, "Days…");

    await enter(session, "Days to keep", "30");

    expect(within(asked() as HTMLElement).getByText("7 downloads will be removed from history. The files stay. 3 more will be removed once Bitwire has confirmed this computer's clock, after about 20 minutes of running.")).toBeTruthy();
  });

  it("says none go now when only the clock's count is pending, and still asks", async () => {
    const session = await open("history-retention-clock");
    await pick(session, "Days…");

    await enter(session, "Days to keep", "400");

    expect(within(asked() as HTMLElement).getByText("No downloads are removed now. 3 will be removed once Bitwire has confirmed this computer's clock, after about 20 minutes of running. The files stay.")).toBeTruthy();
  });
});

describe("when the Keep history question opens", () => {
  it("opens only when the scheduler lets it, so the Enter that asked it cannot answer it", async () => {
    const session = await open("history-retention");
    await pick(session, "Days…");

    await session.user.type(field("Days to keep"), "30{Enter}");
    await vi.advanceTimersByTimeAsync(0);
    expect(session.scheduler.pending).toBe(1);
    expect(asked()).toBeNull();

    session.scheduler.advance(0);
    expect(asked()).not.toBeNull();
  });

  it("asks once, and gives the focus back to the number field, though the field was left at once after Enter", async () => {
    const session = await open("history-retention-stored");
    await session.user.click(field("Days to keep"));
    await session.user.keyboard("{ArrowDown}{Enter}");

    await session.user.tab();
    await flush();

    expect(session.count).toHaveBeenCalledTimes(1);
    expect(screen.getAllByRole("alertdialog")).toHaveLength(1);
    await session.user.click(screen.getByRole("button", { name: "Keep current setting" }));
    await flush();
    expect(document.activeElement).toBe(field("Days to keep"));
  });

  it("reads once and opens one question when the field is left while the count is still being read", async () => {
    const session = await open("history-retention-stored");
    let release: () => void = () => undefined;
    session.count.mockImplementationOnce(() => new Promise((resolve) => (release = () => resolve({ count: 1 }))));
    await session.user.click(field("Days to keep"));
    await session.user.keyboard("{ArrowDown}{Enter}");

    await session.user.tab();
    release();
    await flush();

    expect(session.count).toHaveBeenCalledTimes(1);
    expect(screen.getAllByRole("alertdialog")).toHaveLength(1);
  });
});
