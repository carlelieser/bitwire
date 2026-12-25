import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { fakeApi } from "../request/fakeApi";
import type { FolderPicker } from "../shell";
import { LiveCategoriesWindow } from "../testing/liveCategories";
import { person, settleReads } from "../testing/user";
import { AddDialog } from "./AddDialog";

const LINK = "https://files.example/quarterly";

async function open(chooseFolder: FolderPicker = async () => null) {
  const { api, calls, transport } = await fakeApi("category-field");
  render(() => (
    <LiveCategoriesWindow api={api} transport={transport}>
      <AddDialog api={api} transport={transport} isStandalone initial={LINK} sizeBase={1000} isMac={false} onClose={() => undefined} onAdded={() => undefined} chooseFolder={chooseFolder} />
    </LiveCategoriesWindow>
  ));
  await settleReads();
  const user = person();
  await user.type(screen.getByLabelText("Name"), "report.pdf");
  await user.click(overwrite());
  return { user, calls };
}

const overwrite = () => screen.getByRole("checkbox", { name: "Overwrite" }) as HTMLInputElement;
const folder = () => screen.getByLabelText("Folder") as HTMLInputElement;
const select = (name: RegExp) => screen.getByRole("button", { name });
const sentOptions = (calls: [string, unknown][]) => JSON.stringify(calls.filter(([method]) => method === "job.add").map(([, params]) => params));

/** Picks an option with the keyboard: opens on the chosen one, walks with the arrows. */
async function pickByKeyboard(user: ReturnType<typeof person>, name: RegExp, label: string) {
  select(name).focus();
  await user.keyboard("{Enter}");
  const options = screen.getAllByRole("option");
  const from = Math.max(0, options.findIndex((option) => option.getAttribute("aria-selected") === "true"));
  const steps = options.map((option) => option.textContent).indexOf(label) - from;
  await user.keyboard(`${steps < 0 ? "{ArrowUp}" : "{ArrowDown}"}`.repeat(Math.abs(steps)));
  await user.keyboard("{Enter}");
  await settleReads();
}

async function pickByPointer(user: ReturnType<typeof person>, name: RegExp, label: string) {
  await user.click(select(name));
  await user.click(screen.getByRole("option", { name: label }));
  await settleReads();
}

const IN_DOWNLOADS = "If report.pdf exists in /Users/preview/Downloads/Documents, it goes to the Trash when the download is complete.";

describe("Overwrite and the folder a row is saved to", () => {
  it("names the folder the row goes to, resolved as the Folder field shows it", async () => {
    await open();

    expect(screen.getByText(IN_DOWNLOADS)).toBeTruthy();
  });

  it("names the folder typed in the dialog", async () => {
    const { user } = await open();
    await user.type(folder(), "/data/reports");

    expect(overwrite().checked).toBe(false);
    await user.click(overwrite());
    expect(screen.getByText("If report.pdf exists in /data/reports, it goes to the Trash when the download is complete.")).toBeTruthy();
  });

  it("lets go of Overwrite when the folder is typed, and sends no policy", async () => {
    const { user, calls } = await open();

    await user.type(folder(), "/data");

    expect(overwrite().checked).toBe(false);
    await user.click(screen.getByRole("button", { name: "Download" }));
    await settleReads();
    expect(sentOptions(calls)).not.toContain("overwrite");
  });

  it("lets go of Overwrite when a folder is chosen with the picker", async () => {
    const { user } = await open(async () => ({ kind: "chosen", path: "/Volumes/Other" }));

    await user.click(screen.getByRole("button", { name: "Choose…" }));
    await settleReads();

    expect(folder().value).toBe("/Volumes/Other");
    expect(overwrite().checked).toBe(false);
  });

  it("keeps Overwrite when the picker is cancelled", async () => {
    const { user } = await open();

    await user.click(screen.getByRole("button", { name: "Choose…" }));
    await settleReads();

    expect(overwrite().checked).toBe(true);
  });

  it("lets go of Overwrite when the category is chosen with the keyboard", async () => {
    const { user } = await open();

    await pickByKeyboard(user, /^Category/, "Archives");

    expect(overwrite().checked).toBe(false);
    expect(overwrite().disabled).toBe(false);
  });

  it("lets go of Overwrite when the category is chosen with the pointer", async () => {
    const { user } = await open();

    await pickByPointer(user, /^Category/, "Archives");

    expect(overwrite().checked).toBe(false);
  });

  it("lets go of Overwrite when the queue is chosen with the pointer, and then names the queue's folder", async () => {
    const { user } = await open();

    await pickByPointer(user, /^Queue/, "Work");

    expect(overwrite().checked).toBe(false);
    await user.click(overwrite());
    expect(screen.getByText("If report.pdf exists in /Users/preview/Work, it goes to the Trash when the download is complete.")).toBeTruthy();
  });

  it("lets go of Overwrite when the queue is chosen with the keyboard", async () => {
    const { user } = await open();

    await pickByKeyboard(user, /^Queue/, "Media");

    expect(overwrite().checked).toBe(false);
  });
});
