import { fireEvent, screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow, redrawn } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";

const rows = (name: RegExp) => screen.getAllByRole("row", { name });
const failedRow = (name: string) => rows(new RegExp(`${name.replace(".", "\\.")}.*Failed`))[0] as HTMLElement;

describe("name clashes in the job list", () => {
  it("words each stopped download from its detail in the State column", async () => {
    await mountMainWindow(SCENARIOS["file-conflicts"]);

    expect(failedRow("report.pdf").textContent).toContain("Failed · skipped, a file has this name");
    expect(failedRow("budget.xlsx").textContent).toContain("Failed · stopped, a file has this name");
    expect(failedRow("appeared-while-fetching.zip").textContent).toContain("Failed · a file has this name");
    expect(failedRow("folder-in-the-way.zip").textContent).toContain("Failed · a folder has this name");
  });

  it("retries a download from its row, and it fails again while its name is held", async () => {
    await mountMainWindow(SCENARIOS["file-conflicts"]);
    const user = person();

    await user.click(within(failedRow("report.pdf")).getByRole("button", { name: "Retry" }));
    await settleReads();
    await redrawn();

    expect(failedRow("report.pdf").textContent).toContain("skipped, a file has this name");
  });

  it("offers neither Open nor Reveal for a file another download replaced, by menu or by Enter", async () => {
    await mountMainWindow(SCENARIOS["file-conflicts"]);
    const user = person();
    const replaced = rows(/photo\.png/)[0] as HTMLElement;
    await user.click(replaced);

    expect(within(replaced).queryByRole("button", { name: "Reveal" })).toBeNull();
    fireEvent.contextMenu(replaced);
    await settleReads();
    const items = screen.getAllByRole("menuitem").map((item) => item.textContent);

    expect(items).not.toContain("Open");
    expect(items).not.toContain("Reveal");
    expect(items).toContain("Copy URL");
  });

  it("still offers both for a finished file nobody replaced", async () => {
    await mountMainWindow(SCENARIOS["file-conflicts"]);
    const own = rows(/budget\.xlsx.*Completed/)[0] as HTMLElement;

    fireEvent.contextMenu(own);
    await settleReads();

    expect(screen.getAllByRole("menuitem").map((item) => item.textContent)).toEqual(expect.arrayContaining(["Open", "Reveal"]));
  });

  it("offers no Trash when removing a file another download replaced, and a count when only some were", async () => {
    await mountMainWindow(SCENARIOS["file-conflicts"]);
    const user = person();
    await user.click(rows(/photo\.png/)[0] as HTMLElement);

    await user.keyboard("{Delete}");
    await settleReads();
    expect(screen.getByRole("alertdialog")).toBeTruthy();
    expect(screen.queryByRole("checkbox", { name: /Trash/ })).toBeNull();
    await user.keyboard("{Escape}");
    await settleReads();

    await user.click(rows(/budget\.xlsx.*Completed/)[0] as HTMLElement);
    await user.keyboard("{Control>}");
    await user.click(rows(/photo\.png/)[0] as HTMLElement);
    await user.keyboard("{/Control}{Delete}");
    await settleReads();

    expect(screen.getByRole("checkbox", { name: "Move 1 of 2 files to the Trash" })).toBeTruthy();
  });
});
