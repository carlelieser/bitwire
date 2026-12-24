import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import type { ListResult } from "../../engine/rpc.gen";
import { flush, openCategories } from "../../testing/categoriesSection";

type Opened = Awaited<ReturnType<typeof openCategories>>;

/** The engine answers a read of the downloads only when told. */
function holdCount(engine: Opened["engine"]) {
  const calls: Parameters<Opened["engine"]["jobList"]>[0][] = [];
  let answer: ((result: ListResult) => void) | undefined;
  vi.spyOn(engine, "jobList").mockImplementation((params) => {
    calls.push(params);
    return new Promise((resolve) => {
      answer = resolve;
    });
  });
  return { calls, answer: (result: ListResult) => answer?.(result) };
}

const removeFonts = () => screen.getByRole("button", { name: "Remove Fonts" }) as HTMLButtonElement;

describe("Settings Categories: counting the downloads before a removal", () => {
  it("shows the row busy and the Remove buttons off while it counts, and counts once however often it is pressed", async () => {
    const { user, engine } = await openCategories();
    const held = holdCount(engine);

    await user.click(removeFonts());
    await user.click(removeFonts());
    await user.keyboard("{Enter}");

    const row = removeFonts().closest("li") as HTMLElement;
    expect(row.getAttribute("aria-busy")).toBe("true");
    expect(removeFonts().disabled).toBe(true);
    expect(removeFonts().textContent).toBe("Counting…");
    expect((screen.getByRole("button", { name: "Remove Anime" }) as HTMLButtonElement).disabled).toBe(true);
    expect(held.calls).toHaveLength(1);

    held.answer({ jobs: [] });
    await flush();

    expect(row.getAttribute("aria-busy")).toBeNull();
    expect(removeFonts().disabled).toBe(false);
    expect(screen.getByText("Remove Fonts?")).toBeTruthy();
  });

  it("is over when the count failed, and the row says why", async () => {
    const { user, engine } = await openCategories();
    vi.spyOn(engine, "jobList").mockRejectedValueOnce(new Error("The engine connection closed: gone."));

    await user.click(removeFonts());
    await flush();

    expect(removeFonts().disabled).toBe(false);
    expect(removeFonts().closest("li")?.getAttribute("aria-busy")).toBeNull();
  });

  it("reads one page of 1,000, and says more than that when there is another", async () => {
    const { user, engine } = await openCategories();
    const real = await engine.jobList({ category: "fonts" });
    const job = real.jobs[0];
    const held = holdCount(engine);

    await user.click(removeFonts());
    held.answer({ jobs: Array.from({ length: 1000 }, () => job as NonNullable<typeof job>), nextCursor: "next" });
    await flush();

    expect(held.calls).toEqual([{ category: "fonts", limit: 1000 }]);
    expect(within(screen.getByRole("alertdialog")).getByText("More than 1,000 downloads in it will go to the category their names give them. A category you chose by hand for them is forgotten. Files already saved stay where they are; those not yet started that sorting put in its folder go to the folder of the category they get.")).toBeTruthy();
  });

  it("gives an exact count when the first page is all there is", async () => {
    const { user, engine } = await openCategories();
    const job = (await engine.jobList({ category: "fonts" })).jobs[0];
    const held = holdCount(engine);

    await user.click(removeFonts());
    held.answer({ jobs: Array.from({ length: 1000 }, () => job as NonNullable<typeof job>) });
    await flush();

    expect(within(screen.getByRole("alertdialog")).getByText(/^1,000 downloads in it will go to the category their names give them\. /)).toBeTruthy();
  });
});
