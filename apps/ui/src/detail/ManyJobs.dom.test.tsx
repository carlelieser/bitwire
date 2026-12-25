// The multi-selection pane: the context menu's actions, those that don't fit
// under More, the limit line, and the heading (FEATURES §5 "Detail pane", P-74).

import { render, screen, within } from "@solidjs/testing-library";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { menuGroups, queueChoices } from "../jobs/actions";
import { menuModel } from "../jobs/menuItems";
import type { Row } from "../jobs/table";
import { job } from "../sidebar/fixtures";
import { describedBy } from "../testing/described";
import { rowOf } from "../testing/signIn";
import { person, settleReads } from "../testing/user";
import { ManyJobs } from "./ManyJobs";

const QUEUES = queueChoices(new Map([["q1", "Default"], ["q2", "Night"]]));
const MIXED: Row[] = [rowOf(job("j1", { state: "active" })), rowOf(job("j2", { state: "complete" })), rowOf(job("j3", { state: "failed" }))];

let resize: () => void = () => undefined;
let paneWidth = 10_000;

beforeEach(() => {
  vi.stubGlobal(
    "ResizeObserver",
    class {
      constructor(callback: () => void) {
        resize = callback;
      }
      observe(): void {}
      disconnect(): void {}
    },
  );
  const widthOf = (element: HTMLElement) => (element.dataset["action"] !== undefined ? 100 : element.dataset["more"] !== undefined ? 60 : 0);
  vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockImplementation(function (this: HTMLElement) {
    return widthOf(this);
  });
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockImplementation(function (this: HTMLElement) {
    return this.classList.contains("detail-actions") ? paneWidth : 0;
  });
});

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  paneWidth = 10_000;
});

function show(rows: readonly Row[] = MIXED, onAction = vi.fn()) {
  render(() => <ManyJobs rows={rows} queues={QUEUES} sizeBase={1000} isDisabled={false} onAction={onAction} />);
  return onAction;
}

const names = () => screen.getAllByRole("button").map((button) => button.textContent);

describe("the actions of the multi-selection pane", () => {
  it("are the context menu's, in its order, with Cancel… and Remove… last", () => {
    show();

    const menu = menuModel(menuGroups(MIXED, false, QUEUES)).groups.flat().map((item) => item.label);
    expect(names()).toEqual(menu);
    expect(names().slice(-2)).toEqual(["Cancel…", "Remove…"]);
  });

  it("do what the menu's do, and Move to queue lists the queues", async () => {
    const onAction = show();
    const user = person();

    await user.click(screen.getByRole("button", { name: "Move to top" }));
    await user.click(screen.getByRole("button", { name: "Move to queue" }));
    await user.click(await screen.findByRole("menuitem", { name: "Night" }));

    expect(onAction.mock.calls).toEqual([
      ["moveTop", ["j1", "j3"], undefined],
      ["moveToQueue", ["j1", "j3"], "q2"],
    ]);
  });
});

describe("the actions that don't fit the pane's width", () => {
  it("go under a More button, in their groups, and none is dropped", async () => {
    paneWidth = 250;
    show();
    const all = menuModel(menuGroups(MIXED, false, QUEUES)).groups.flat().map((item) => item.label);

    expect(names()).toEqual([all[0], "More"]);
    await person().click(screen.getByRole("button", { name: "More" }));
    const menu = await screen.findByRole("menu", { name: "More actions" });

    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent?.trim())).toEqual(all.slice(1));
    expect(within(menu).getAllByRole("separator").length).toBeGreaterThan(0);
  });

  it("come back as buttons when the pane widens", async () => {
    paneWidth = 250;
    show();
    paneWidth = 10_000;
    resize();
    await settleReads();

    expect(names()).not.toContain("More");
  });
});

describe("the pane over 1,000 selected downloads", () => {
  const many = Array.from({ length: 1001 }, (_, index) => rowOf(job(`j${index + 1}`, { state: index % 3 === 0 ? "complete" : index % 3 === 1 ? "failed" : "active" })));

  it("shows the five capped actions disabled, with the limit line under them", () => {
    show(many);

    const note = screen.getByText("Select at most 1,000 downloads for these.");
    const disabled = screen.getAllByRole("button").filter((button) => button.hasAttribute("disabled"));
    expect(disabled.map((button) => button.textContent)).toEqual(["Re-download", "Open", "Reveal", "Copy URL", "Edit…"]);
    expect(disabled.every((button) => button.getAttribute("aria-describedby") === note.id)).toBe(true);
    expect(names().slice(-2)).toEqual(["Cancel…", "Remove…"]);
  });

  it("describes the capped items under More by the limit line, which ends that menu and can't be chosen", async () => {
    paneWidth = 250;
    show(many);
    await person().click(screen.getByRole("button", { name: "More" }));
    const menu = await screen.findByRole("menu", { name: "More actions" });

    const capped = within(menu)
      .getAllByRole("menuitem")
      .filter((item) => item.getAttribute("aria-disabled") === "true");
    expect(capped.map((item) => item.textContent?.trim())).toEqual(["Re-download", "Open", "Reveal", "Copy URL", "Edit…"]);
    expect(capped.map(describedBy)).toEqual(Array(5).fill("Select at most 1,000 downloads for these."));
    const last = [...menu.querySelectorAll("p, [role='menuitem']")].at(-1);
    expect(last?.textContent).toBe("Select at most 1,000 downloads for these.");
    expect(last?.getAttribute("role")).toBeNull();
    expect(within(menu).queryByRole("menuitem", { name: "Select at most 1,000 downloads for these." })).toBeNull();
  });

  it("adds no limit line to More when nothing under it is capped", async () => {
    paneWidth = 250;
    show();
    await person().click(screen.getByRole("button", { name: "More" }));
    const menu = await screen.findByRole("menu", { name: "More actions" });

    expect(within(menu).queryByText("Select at most 1,000 downloads for these.")).toBeNull();
  });

  it("heads the pane with the count in the system's number format", () => {
    show(many);

    expect(screen.getByRole("heading", { name: "1,001 selected" })).toBeTruthy();
  });
});
