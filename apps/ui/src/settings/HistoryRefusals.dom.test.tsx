import { screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { formatNumbersInEnglish } from "../testing/englishNumbers";
import { asked, enter, field, flush, kept, open, pick, trigger } from "../testing/keepHistorySession";

formatNumbersInEnglish();

describe("a refused Keep history value", () => {
  it.each([
    ["notACount", "Days to keep", "1.5", "Enter a whole number."],
    ["tooSmall", "Days to keep", "0", "Enter a number of days from 1 to 36,500."],
    ["tooLarge", "Days to keep", "36501", "Enter a number of days from 1 to 36,500."],
    ["tooLarge", "Downloads to keep", "1000001", "Enter a number of downloads from 1 to 1,000,000."],
    ["notARetention", "Days to keep", "soon", "Enter a number of days or downloads, or choose Forever."],
  ] as const)("shows what the engine's %s rule says, from its data", async (_rule, name, text, message) => {
    const session = await open("history-retention");
    await pick(session, name === "Days to keep" ? "Days…" : "Items…");

    await enter(session, name, text);

    expect(screen.getByText(message)).toBeTruthy();
    expect(asked()).toBeNull();
    expect(session.patch).not.toHaveBeenCalled();
    expect(await kept(session.engine)).toBe("forever");
    expect(field(name).value).toBe(text);
  });

  it("restores the saved value on Esc and clears the reason, with nothing sent again on leaving", async () => {
    const session = await open("history-retention-stored");
    await enter(session, "Days to keep", "0");
    expect(screen.getByText("Enter a number of days from 1 to 36,500.")).toBeTruthy();

    await session.user.keyboard("{Escape}");
    await session.user.tab();
    await flush();

    expect(field("Days to keep").value).toBe("400");
    expect(screen.queryByText("Enter a number of days from 1 to 36,500.")).toBeNull();
    expect(session.patch).not.toHaveBeenCalled();
  });

  it("clears the reason when the number is edited, and does not send the refused number again on leaving", async () => {
    const session = await open("history-retention-stored");
    await enter(session, "Days to keep", "0");
    const counted = session.count.mock.calls.length;

    await session.user.tab();
    await flush();
    expect(session.count.mock.calls.length).toBe(counted);

    await session.user.click(field("Days to keep"));
    await session.user.keyboard("1");
    expect(screen.queryByText("Enter a number of days from 1 to 36,500.")).toBeNull();
  });

  it("shows the reason under the row, and sends nothing, when reading the count fails for another cause", async () => {
    const session = await open("history-retention");
    await pick(session, "Days…");
    session.count.mockRejectedValueOnce(new Error("The engine is away."));

    await enter(session, "Days to keep", "30");

    expect(screen.getByText("The engine is away.")).toBeTruthy();
    expect(asked()).toBeNull();
    expect(session.patch).not.toHaveBeenCalled();
    expect(field("Days to keep").value).toBe("30");
  });

  it("is shown for a value that would remove nothing too, when the engine refuses the change itself", async () => {
    const session = await open("history-retention");
    await pick(session, "Days…");
    vi.spyOn(session.engine, "historyCountExpired").mockResolvedValue({ count: 0 });

    await enter(session, "Days to keep", "0");

    expect(screen.getByText("Enter a number of days from 1 to 36,500.")).toBeTruthy();
    expect(await kept(session.engine)).toBe("forever");
  });
});

describe("the Keep history setting, fixed", () => {
  it("is disabled, with the variable named, when a variable fixes it", async () => {
    const { user } = await open("history-retention-variable");

    expect((trigger() as HTMLButtonElement).disabled).toBe(true);
    expect(field("Days to keep").disabled).toBe(true);
    expect(field("Days to keep").value).toBe("30");
    expect(screen.getByText("Set by the BITWIRE_HISTORY_RETENTION variable.")).toBeTruthy();
    await user.click(trigger());
    expect(screen.queryByRole("listbox")).toBeNull();
  });

  it("is disabled, with the policy's note, when the managed policy fixes it", async () => {
    const { patch } = await open("policy-locked");

    expect((trigger() as HTMLButtonElement).disabled).toBe(true);
    expect(field("Days to keep").disabled).toBe(true);
    expect(field("Days to keep").value).toBe("90");
    expect(screen.getAllByText("Set by your organization's policy.").length).toBeGreaterThan(0);
    expect(patch).not.toHaveBeenCalled();
  });
});

describe("Restore defaults in Downloads", () => {
  it("returns Keep history to Forever, asking nothing about the history", async () => {
    const session = await open("history-retention-stored");

    await session.user.click(screen.getByRole("button", { name: "Restore defaults" }));
    await session.user.click(screen.getByRole("button", { name: "Restore" }));
    await flush();

    expect(await kept(session.engine)).toBe("forever");
    expect(trigger().textContent).toContain("Forever");
    expect(screen.queryByRole("spinbutton")).toBeNull();
    expect(session.count).not.toHaveBeenCalled();
  });
});
