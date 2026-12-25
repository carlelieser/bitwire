// The Overview tab's Details list: its rows in the spec's order, the Category
// row, and the Folder row's Reveal (FEATURES §5 "Detail pane", Overview item 5).

import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { CategoriesProvider } from "../categories/context";
import { DEFAULT_BUILTIN, FALLBACK_CATEGORIES, itemsOf } from "../categories/list";
import type { JobView } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import { person } from "../testing/user";
import { rowOf } from "../testing/signIn";
import { Details } from "./Details";

const LIVE = { ...FALLBACK_CATEGORIES, isLoaded: true, items: itemsOf(DEFAULT_BUILTIN, [{ id: "deep", name: "Deep archives", extensions: ["deep"] }]) };

const FINISHED: JobView = { ...job("j1", { state: "complete" }), directory: "/Users/preview/Downloads", completedAt: 1_800_000_100, mime: "application/pdf", hasRanges: true, category: "documents" };

function show(entry: JobView, onReveal: () => void = () => undefined) {
  render(() => (
    <CategoriesProvider value={() => LIVE}>
      <Details row={rowOf(entry)} queueName="Default" onReveal={onReveal} />
    </CategoriesProvider>
  ));
}

const labels = () => [...document.querySelectorAll("dt")].map((term) => term.textContent);
const value = (label: string) => [...document.querySelectorAll("dt")].find((term) => term.textContent === label)?.nextElementSibling as HTMLElement;

describe("the rows of the Details list", () => {
  it("come in the order the spec gives", () => {
    show(FINISHED);

    expect(labels()).toEqual(["Folder", "URL", "Queue", "Category", "Added", "Completed", "Type", "Resumable"]);
  });
});

describe("the Category row", () => {
  it.each([
    ["other", "Other"],
    ["documents", "Documents"],
    ["deep", "Deep archives"],
    ["retired", "retired"],
  ])("names a job in %s as %s", (category, name) => {
    show({ ...FINISHED, category });

    expect(value("Category").textContent).toBe(name);
  });
});

describe("the Folder row's Reveal", () => {
  it("reveals the job's file when pressed, and by the keyboard", async () => {
    const onReveal = vi.fn();
    show(FINISHED, onReveal);
    const user = person();
    const button = screen.getByRole("button", { name: "Reveal" });

    await user.click(button);
    button.focus();
    await user.keyboard("{Enter}");

    expect(onReveal).toHaveBeenCalledTimes(2);
  });

  it("is off while the job has no folder yet", () => {
    show({ ...FINISHED, directory: undefined });

    expect(screen.getByRole("button", { name: "Reveal" }).hasAttribute("disabled")).toBe(true);
    expect(labels()[0]).toBe("Folder");
  });

  it("is off while the job has no file to show", () => {
    show({ ...FINISHED, state: "active", completedAt: undefined });

    expect(screen.getByRole("button", { name: "Reveal" }).hasAttribute("disabled")).toBe(true);
  });
});
