import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow } from "../testing/mainWindow";
import { ViewTitle } from "./ViewTitle";

describe("the list toolbar's buttons when their words are hidden in a narrow list (P-172)", () => {
  it("Add keeps its name as its accessible name and its tooltip", () => {
    render(() => <ViewTitle name="All" count="3" onAdd={() => undefined}>{null}</ViewTitle>);

    const add = screen.getByRole("button", { name: "Add" });

    expect(add.getAttribute("aria-label")).toBe("Add");
    expect(add.getAttribute("title")).toBe("Add");
    expect(add.querySelector(".collapsible")?.textContent).toBe("Add");
  });

  it("Filter keeps its name as its accessible name and its tooltip", async () => {
    await mountMainWindow(SCENARIOS.categories);

    const filter = screen.getByRole("button", { name: "Filter" });

    expect(filter.getAttribute("title")).toBe("Filter");
    expect(filter.querySelector(".collapsible")?.textContent).toBe("Filter");
  });
});
