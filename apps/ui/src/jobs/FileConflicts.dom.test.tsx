import { fireEvent, screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow, redrawn } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";

const rows = (name: RegExp) => screen.getAllByRole("row", { name });
const failedRow = (name: string) => rows(new RegExp(`${name.replace(".", "\\.")}.*Failed`))[0] as HTMLElement;
/** The State column holds the state's detail with a no-break space before its "·"; the words are what this test is about. */
const failedWords = (name: string) => failedRow(name).textContent?.replace(/\s+/g, " ");

describe("name clashes in the job list", () => {
  it("words each stopped download from its detail in the State column", async () => {
    await mountMainWindow(SCENARIOS["file-conflicts"]);

    expect(failedWords("report.pdf")).toContain("Failed · skipped, a file has this name");
    expect(failedWords("budget.xlsx")).toContain("Failed · stopped, a file has this name");
    expect(failedWords("appeared-while-fetching.zip")).toContain("Failed · a file has this name");
    expect(failedWords("folder-in-the-way.zip")).toContain("Failed · a folder has this name");
  });

  it("retries a download from its row, and it fails again while its name is held", async () => {
    let retried: ReturnType<typeof vi.spyOn> | undefined;
    const { engine } = await mountMainWindow(SCENARIOS["file-conflicts"], (fake) => void (retried = vi.spyOn(fake, "jobRetry")));
    const user = person();
    const { jobs } = await engine.jobList({});
    const stopped = jobs.find((job) => job.name === "report.pdf" && job.state === "failed");

    await user.click(within(failedRow("report.pdf")).getByRole("button", { name: "Retry" }));
    await settleReads();
    await redrawn();

    expect(retried).toHaveBeenCalledTimes(1);
    expect(retried?.mock.calls[0]).toEqual([{ ids: [stopped?.id] }]);
    expect(failedRow("report.pdf").textContent).toContain("skipped, a file has this name");
  });

  it("runs a download from its row once nothing holds its name", async () => {
    let retried: ReturnType<typeof vi.spyOn> | undefined;
    await mountMainWindow(SCENARIOS["file-conflicts"], (engine) => void (retried = vi.spyOn(engine, "jobRetry")));
    const user = person();

    await user.click(within(failedRow("appeared-while-fetching.zip")).getByRole("button", { name: "Retry" }));
    await settleReads();
    await redrawn();

    expect(retried).toHaveBeenCalledTimes(1);
    expect(screen.queryAllByRole("row", { name: /appeared-while-fetching\.zip.*Failed/ })).toHaveLength(0);
    expect(rows(/appeared-while-fetching\.zip/)).toHaveLength(1);
  });

  it("offers neither Open nor Reveal for a file another download replaced, by menu", async () => {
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

  it("opens nothing for a file another download replaced on Enter or double-click, and opens a file nobody replaced", async () => {
    const { shellCalls } = await mountMainWindow(SCENARIOS["file-conflicts"]);
    const user = person();
    const replaced = rows(/photo\.png/)[0] as HTMLElement;

    await user.click(replaced);
    await user.keyboard("{Enter}");
    await user.dblClick(replaced);
    await settleReads();
    expect(shellCalls.filter((call) => call.startsWith("openJobFile"))).toEqual([]);

    const own = rows(/budget\.xlsx.*Completed/)[0] as HTMLElement;
    await user.click(own);
    await user.keyboard("{Enter}");
    await settleReads();
    expect(shellCalls.filter((call) => call.startsWith("openJobFile"))).toHaveLength(1);
    await user.dblClick(own);
    await settleReads();
    expect(shellCalls.filter((call) => call.startsWith("openJobFile"))).toHaveLength(2);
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
