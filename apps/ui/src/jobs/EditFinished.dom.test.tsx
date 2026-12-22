import { screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { FINISHED } from "../preview/categoryFieldJobs";
import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";

const rowOf = (name: string) => screen.getByRole("row", { name: new RegExp(name.replace(".", "\\.")) });

describe("⌘/Ctrl+E on the list", () => {
  it("opens the sheet of a lone finished job, for its category alone", async () => {
    await mountMainWindow(SCENARIOS["category-field"]);
    const user = person();
    await user.click(rowOf(FINISHED));

    await user.keyboard("{Control>}e{/Control}");
    await settleReads();

    expect(screen.getByText("Edit download")).toBeTruthy();
    expect(screen.getByRole("button", { name: /^Category/ })).toBeTruthy();
    expect(screen.queryByLabelText("Name")).toBeNull();
  });

  it("opens nothing for several finished jobs", async () => {
    await mountMainWindow(SCENARIOS.all, () => localStorage.setItem("sidebar-view", "state:completed"));
    const user = person();
    await user.click(screen.getAllByRole("row")[1] as HTMLElement);
    await user.keyboard("{Control>}a{/Control}");
    expect(screen.getAllByRole("row", { selected: true }).length).toBeGreaterThan(1);

    await user.keyboard("{Control>}e{/Control}");
    await settleReads();

    expect(screen.queryByText(/^Edit \d* ?downloads?$/)).toBeNull();
  });
});
