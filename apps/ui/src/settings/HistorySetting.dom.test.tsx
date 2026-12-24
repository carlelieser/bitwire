import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { asked, enter, field, flush, kept, open, pick, trigger } from "../testing/keepHistorySession";

describe("the Keep history setting", () => {
  it("offers Forever, Days…, and Items…, and starts at what the engine holds", async () => {
    const { user } = await open("history-retention");
    expect(trigger().textContent).toContain("Forever");
    expect(screen.queryByRole("spinbutton")).toBeNull();

    await user.click(trigger());

    expect(within(screen.getByRole("listbox")).getAllByRole("option").map((option) => option.textContent)).toEqual(["Forever", "Days…", "Items…"]);
  });

  it("shows the number of a stored value in its field, in the unit it was kept in", async () => {
    await open("history-retention-stored");

    expect(trigger().textContent).toContain("Days…");
    expect(field("Days to keep").value).toBe("400");
  });

  it("sends nothing when Days… is picked until a number is entered", async () => {
    const session = await open("history-retention");

    await pick(session, "Days…");

    expect(field("Days to keep").value).toBe("");
    expect(session.patch).not.toHaveBeenCalled();
    expect(session.count).not.toHaveBeenCalled();
    expect(await kept(session.engine)).toBe("forever");
  });

  it("sets a value at once, asking nothing, when it would remove no download", async () => {
    const session = await open("history-retention");
    await pick(session, "Items…");

    await enter(session, "Downloads to keep", "500");

    expect(asked()).toBeNull();
    expect(await kept(session.engine)).toBe("500 items");
    expect(session.count).toHaveBeenCalledWith({ retention: "500 items" });
  });

  it("asks first when a value would remove downloads, with the engine's count, and sets nothing yet", async () => {
    const session = await open("history-retention");
    await pick(session, "Days…");

    await enter(session, "Days to keep", "30");

    const dialog = within(asked() as HTMLElement);
    expect(dialog.getByText("7 downloads will be removed from history. The files stay.")).toBeTruthy();
    expect(session.patch).not.toHaveBeenCalled();
    expect(await kept(session.engine)).toBe("forever");
  });

  it("words one download in the singular", async () => {
    const session = await open("history-retention-stored");

    await enter(session, "Days to keep", "399");

    expect(within(asked() as HTMLElement).getByText("1 download will be removed from history. The file stays.")).toBeTruthy();
  });

  it("leaves the value unchanged and sends no patch when the safe button is pressed", async () => {
    const session = await open("history-retention");
    await pick(session, "Days…");
    await enter(session, "Days to keep", "30");

    await session.user.click(screen.getByRole("button", { name: "Keep current setting" }));
    await flush();

    expect(asked()).toBeNull();
    expect(session.patch).not.toHaveBeenCalled();
    expect(await kept(session.engine)).toBe("forever");
    expect(trigger().textContent).toContain("Forever");
    expect(screen.queryByRole("spinbutton")).toBeNull();
  });

  it("leaves the value unchanged when the dialog is dismissed with Escape", async () => {
    const session = await open("history-retention");
    await pick(session, "Items…");
    await enter(session, "Downloads to keep", "5");

    await session.user.keyboard("{Escape}");
    await flush();

    expect(asked()).toBeNull();
    expect(session.patch).not.toHaveBeenCalled();
    expect(await kept(session.engine)).toBe("forever");
  });

  it("removes once Remove is pressed, and the field shows the value as the engine keeps it", async () => {
    const session = await open("history-retention");
    await pick(session, "Days…");
    await enter(session, "Days to keep", "30");

    await session.user.click(screen.getByRole("button", { name: "Remove from history" }));
    await flush();

    expect(await kept(session.engine)).toBe("30d");
    expect(session.patch).toHaveBeenCalledWith({ "history.retention": "30d" });
    expect(asked()).toBeNull();
    expect(field("Days to keep").value).toBe("30");
  });

  it("is answered by keyboard: the safe button has the focus, and Enter keeps", async () => {
    const session = await open("history-retention");
    await pick(session, "Days…");
    await enter(session, "Days to keep", "30");
    expect(document.activeElement?.textContent).toBe("Keep current setting");

    await session.user.keyboard("{Enter}");
    await flush();

    expect(session.patch).not.toHaveBeenCalled();
    expect(await kept(session.engine)).toBe("forever");
  });

  it("asks once, though leaving the field for the dialog could send the number again", async () => {
    const session = await open("history-retention");
    await pick(session, "Days…");

    await enter(session, "Days to keep", "30");

    expect(session.count).toHaveBeenCalledTimes(1);
  });

  it("changes the unit of a stored number at once, asking only when that removes downloads", async () => {
    const session = await open("history-retention-stored");

    await pick(session, "Items…");

    expect(session.count).toHaveBeenCalledWith({ retention: "400 items" });
    expect(await kept(session.engine)).toBe("400 items");
    expect(field("Downloads to keep").value).toBe("400");
  });

  it("sets Forever at once, without asking the engine for a count", async () => {
    const session = await open("history-retention-stored");

    await pick(session, "Forever");

    expect(await kept(session.engine)).toBe("forever");
    expect(session.count).not.toHaveBeenCalled();
    expect(asked()).toBeNull();
  });
});
