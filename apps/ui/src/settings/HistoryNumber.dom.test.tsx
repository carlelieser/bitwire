import { describe, expect, it } from "vitest";

import { asked, field, flush, kept, open } from "../testing/keepHistorySession";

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
});
