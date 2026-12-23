// The job list scrolls a row the keyboard moves to into view from where the
// list is now, even when the scroll that put it there has not yet told the
// list (FEATURES §5 "Job list"), as a wheel's last step may not have.

import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow } from "../testing/mainWindow";
import { person } from "../testing/user";

const grid = () => screen.getByRole("grid", { name: "Downloads" });
const rows = () => within(grid()).getAllByRole("row").slice(1);

describe("the job list's keyboard and a scroll not yet seen", () => {
  it("leaves a row already in view where it is", async () => {
    await mountMainWindow(SCENARIOS.all);
    const user = person();
    const viewport = grid().querySelector(".job-viewport") as HTMLElement;
    const rowHeight = Number.parseFloat((grid().querySelector(".job-rows") as HTMLElement).style.height) / (Number(grid().getAttribute("aria-rowcount")) - 1);
    Object.defineProperty(viewport, "clientHeight", { configurable: true, value: 4 * rowHeight });
    await user.click(rows()[1] as HTMLElement);

    viewport.scrollTop = rowHeight;
    await user.keyboard("{ArrowDown}");

    expect(rows()[2]?.getAttribute("aria-selected")).toBe("true");
    expect(viewport.scrollTop).toBe(rowHeight);
  });
});
