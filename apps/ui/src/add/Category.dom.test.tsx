import { fireEvent, render, screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { fakeApi } from "../request/fakeApi";
import { LiveCategoriesWindow } from "../testing/liveCategories";
import { person, settleReads } from "../testing/user";
import { AddDialog } from "./AddDialog";

const FILM = "https://files.example/film.mkv";
const REPORT = "https://files.example/report.pdf";

async function open(text: string) {
  const { api, calls, transport } = await fakeApi("category-field");
  render(() => (
    <LiveCategoriesWindow api={api} transport={transport}>
      <AddDialog api={api} transport={transport} isStandalone initial={text} findJob={() => undefined} sizeBase={1000} isMac={false} onClose={() => undefined} onAdded={() => undefined} chooseFolder={async () => null} />
    </LiveCategoriesWindow>
  ));
  await settleReads();
  return { calls, user: person() };
}

const trigger = () => screen.getByRole("button", { name: /^Category/ });
const folder = () => screen.getByLabelText("Folder") as HTMLInputElement;
const spaceAsked = (calls: [string, unknown][]) => calls.filter(([method]) => method === "fs.freeSpace").map(([, params]) => (params as { directory?: string }).directory);
const added = (calls: [string, unknown][]) => calls.find(([method]) => method === "job.add")?.[1] as { inputs: unknown[]; options?: { directory?: string } };

/** Opens the select by keyboard, which starts on the chosen option, and walks to `label` with the arrow keys. */
async function choose(user: ReturnType<typeof person>, label: string) {
  trigger().focus();
  await user.keyboard("{Enter}");
  const options = screen.getAllByRole("option");
  const from = Math.max(0, options.findIndex((option) => option.getAttribute("aria-selected") === "true"));
  const steps = options.map((option) => option.textContent).indexOf(label) - from;
  await user.keyboard(`${steps < 0 ? "{ArrowUp}" : "{ArrowDown}"}`.repeat(Math.abs(steps)));
  await user.keyboard("{Enter}");
  await settleReads();
}

describe("the Category field of one row", () => {
  it("says what the rules pick for the name, ahead of the person's own categories", async () => {
    const { user } = await open(FILM);

    expect(trigger().textContent).toContain("Automatic (Anime)");

    await user.type(screen.getByLabelText("Name"), "paper.pdf");
    expect(trigger().textContent).toContain("Automatic (Documents)");
  });

  it("goes by the media type the probe reports when the name has no extension", async () => {
    await open("https://files.example/by-type-pdf");

    expect(trigger().textContent).toContain("Automatic (Documents)");
  });

  it("sends no category while Automatic", async () => {
    const { calls, user } = await open(FILM);
    await user.click(screen.getByRole("button", { name: "Download" }));
    await settleReads();
    expect(added(calls)?.inputs).toEqual([FILM]);
  });

  it("is chosen by keyboard, and the folder shown is the one the row goes to", async () => {
    const { calls, user } = await open(FILM);
    expect(screen.getByText("From the Anime category")).toBeTruthy();
    expect(folder().placeholder).toBe("/Volumes/Media/Anime");

    await choose(user, "Documents");

    expect(trigger().textContent).toBe("Documents");
    expect(folder().placeholder).toBe("/Users/preview/Downloads/Documents");
    expect(screen.getByText("From the Documents category")).toBeTruthy();
    await vi.advanceTimersByTimeAsync(400);
    expect(spaceAsked(calls).at(-1)).toBe("/Users/preview/Downloads/Documents");
    await user.click(screen.getByRole("button", { name: "Download" }));
    await settleReads();
    expect(added(calls)?.inputs).toEqual([{ input: FILM, category: "documents" }]);
    expect(added(calls)?.options?.directory).toBeUndefined();
  });

  it("hands a row back to the rules when Automatic is chosen again, and sends no category", async () => {
    const { calls, user } = await open(FILM);

    await choose(user, "Documents");
    await choose(user, "Automatic (Anime)");
    await user.click(screen.getByRole("button", { name: "Download" }));
    await settleReads();

    expect(added(calls)?.inputs).toEqual([FILM]);
  });

  it("never replaces a folder the person typed", async () => {
    const { calls, user } = await open(FILM);
    await user.type(folder(), "/tmp/mine");

    await choose(user, "Archives");

    expect(folder().value).toBe("/tmp/mine");
    expect(screen.queryByText(/^From the/)).toBeNull();
    await vi.advanceTimersByTimeAsync(400);
    expect(spaceAsked(calls).at(-1)).toBe("/tmp/mine");
    await user.click(screen.getByRole("button", { name: "Download" }));
    await settleReads();
    expect(added(calls)?.options?.directory).toBe("/tmp/mine");
  });

  it("does not let a key an input method is composing with choose a category", async () => {
    await open(FILM);

    fireEvent.keyDown(trigger(), { key: "d", keyCode: 229 });
    expect(trigger().textContent).toContain("Automatic (Anime)");

    fireEvent.keyDown(trigger(), { key: "d" });
    expect(trigger().textContent).toBe("Documents");
  });
});

describe("the Category field of several rows", () => {
  it("is each row's own, and the folder field says the rows go to their own category's folders", async () => {
    const { user } = await open(`${FILM}\n${REPORT}`);
    expect(screen.getByText("From each file's category")).toBeTruthy();
    expect(folder().placeholder).toBe("Each file's category folder");

    await user.click(screen.getByText("report.pdf"));
    expect(trigger().textContent).toContain("Automatic (Documents)");
    await user.click(screen.getByText("film.mkv"));
    expect(trigger().textContent).toContain("Automatic (Anime)");
  });

  it("shows the engine's refusal of the second row's category on that row alone, until it is chosen again", async () => {
    const { calls, user } = await open(`${FILM}\n${REPORT}`);
    await user.click(screen.getByText("report.pdf"));
    await choose(user, "Retired");

    await user.click(screen.getByRole("button", { name: "Download" }));
    await settleReads();

    expect(added(calls)?.inputs).toEqual([FILM, { input: REPORT, category: "retired" }]);
    expect(screen.getAllByText("Category refused")).toHaveLength(1);
    expect(screen.getByText("This category no longer exists. Choose another, or Automatic.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Download" }).hasAttribute("disabled")).toBe(true);
    await user.click(screen.getByText("film.mkv"));
    expect(screen.queryByText("This category no longer exists. Choose another, or Automatic.")).toBeNull();

    await user.click(screen.getByText("report.pdf"));
    await choose(user, "Documents");
    expect(screen.queryByText("Category refused")).toBeNull();
    expect(screen.getByRole("button", { name: "Download" }).hasAttribute("disabled")).toBe(false);
  });
});

describe("the Category field with the settings kept live", () => {
  it("shows a built-in category under the name the settings give it, in the field, the preview, and the folder", async () => {
    const { api, transport } = await fakeApi("category-field");
    render(() => (
      <LiveCategoriesWindow api={api} transport={transport}>
        <AddDialog api={api} transport={transport} isStandalone initial={REPORT} findJob={() => undefined} sizeBase={1000} isMac={false} onClose={() => undefined} onAdded={() => undefined} chooseFolder={async () => null} />
      </LiveCategoriesWindow>
    ));
    await settleReads();
    expect(trigger().textContent).toContain("Automatic (Documents)");

    const builtin = (await api.settingsGet())["categories.builtin"].map((entry) => (entry.id === "documents" ? { ...entry, name: "Papers" } : entry));
    await api.settingsPatch({ "categories.builtin": builtin });
    await settleReads();

    expect(trigger().textContent).toContain("Automatic (Papers)");
    expect(screen.getByText("From the Papers category")).toBeTruthy();
    expect(folder().placeholder).toBe("/Users/preview/Downloads/Papers");
  });
});
