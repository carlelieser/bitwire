import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { asked, field, flush, kept, open, pick, trigger } from "../testing/keepHistorySession";

describe("the Keep history number field", () => {
  it("saves nothing and asks nothing while an arrow key steps the number", async () => {
    const session = await open("history-retention-stored");

    await session.user.click(field("Days to keep"));
    await session.user.keyboard("{ArrowDown}{ArrowDown}");
    await flush();

    expect(field("Days to keep").value).toBe("398");
    expect(session.count).not.toHaveBeenCalled();
    expect(session.patch).not.toHaveBeenCalled();
    expect(asked()).toBeNull();
  });

  it("saves the stepped number once, on Enter", async () => {
    const session = await open("history-retention-stored");
    await session.user.click(field("Days to keep"));
    await session.user.keyboard("{ArrowDown}");

    await session.user.keyboard("{Enter}");
    await flush();

    expect(session.count).toHaveBeenCalledTimes(1);
    expect(session.count).toHaveBeenCalledWith({ retention: "399d" });
    expect(asked()).not.toBeNull();
  });

  it("saves the number when the field loses focus", async () => {
    const session = await open("history-retention-stored");
    await session.user.click(field("Days to keep"));
    await session.user.keyboard("{ArrowDown}");

    await session.user.tab();
    await flush();

    expect(session.count).toHaveBeenCalledWith({ retention: "399d" });
  });

  it("puts back the saved number on Esc, and sends nothing when the field is left", async () => {
    const session = await open("history-retention-stored");
    await session.user.click(field("Days to keep"));
    await session.user.keyboard("{ArrowDown}{ArrowDown}");

    await session.user.keyboard("{Escape}");
    await session.user.tab();
    await flush();

    expect(field("Days to keep").value).toBe("400");
    expect(session.count).not.toHaveBeenCalled();
    expect(await kept(session.engine)).toBe("400d");
  });

  it("puts back the saved number after typing, on Esc", async () => {
    const session = await open("history-retention-stored");
    await session.user.clear(field("Days to keep"));
    await session.user.type(field("Days to keep"), "12");

    await session.user.keyboard("{Escape}");

    expect(field("Days to keep").value).toBe("400");
  });

  it("fills the field and puts the focus in it on a click of +, saving nothing until the field is left", async () => {
    const session = await open("history-retention-stored");

    await session.user.click(screen.getByRole("button", { name: "Increase Days to keep" }));
    await flush();

    expect(field("Days to keep").value).toBe("401");
    expect(document.activeElement).toBe(field("Days to keep"));
    expect(session.count).not.toHaveBeenCalled();
    expect(session.patch).not.toHaveBeenCalled();
    await session.user.tab();
    await flush();
    expect(await kept(session.engine)).toBe("401d");
  });

  it("does the same for a click of −", async () => {
    const session = await open("history-retention-stored");

    await session.user.click(screen.getByRole("button", { name: "Decrease Days to keep" }));
    await flush();

    expect(field("Days to keep").value).toBe("399");
    expect(document.activeElement).toBe(field("Days to keep"));
    expect(session.count).not.toHaveBeenCalled();
  });

  it("leaves the focus on the select when Esc takes away a field that had no number", async () => {
    const session = await open("history-retention");
    await pick(session, "Days…");
    expect(document.activeElement).toBe(field("Days to keep"));

    await session.user.keyboard("{Escape}");

    expect(document.activeElement).toBe(trigger());
    expect(trigger().textContent).toContain("Forever");
    expect(screen.queryByRole("spinbutton")).toBeNull();
  });

  it("steps a typed number on a click of +, and sends nothing", async () => {
    const session = await open("history-retention-stored");
    await session.user.clear(field("Days to keep"));
    await session.user.type(field("Days to keep"), "399");

    await session.user.click(screen.getByRole("button", { name: "Increase Days to keep" }));
    await flush();

    expect(field("Days to keep").value).toBe("400");
    expect(session.count).not.toHaveBeenCalled();
    expect(session.patch).not.toHaveBeenCalled();
    expect(asked()).toBeNull();
  });

  it("steps five times from the number shown on five clicks of −, then asks once about the shown number on Enter", async () => {
    const session = await open("history-retention-stored");

    for (let click = 0; click < 5; click++) {
      await session.user.click(screen.getByRole("button", { name: "Decrease Days to keep" }));
    }
    await flush();

    expect(field("Days to keep").value).toBe("395");
    expect(session.count).not.toHaveBeenCalled();
    await session.user.keyboard("{Enter}");
    await flush();
    vi.advanceTimersByTime(250);
    expect(session.count).toHaveBeenCalledTimes(1);
    expect(session.count).toHaveBeenCalledWith({ retention: "395d" });
    expect(within(asked() as HTMLElement).getByRole("heading").textContent).toBe("Remove downloads older than 395 days from history?");
  });
});
