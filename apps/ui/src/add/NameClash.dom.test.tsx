import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { fakeApi } from "../request/fakeApi";
import { LiveCategoriesWindow } from "../testing/liveCategories";
import { person, settleReads } from "../testing/user";
import { AddDialog } from "./AddDialog";
import { NAME_DELAY_MS } from "./namePreview";

const LINK = "https://files.example/quarterly";
/** The name of a finished download in the `all` scenario, so a file of that name is in the default folder. */
const TAKEN = "complete-example.pdf";
/** The name of a running download in the `all` scenario, which holds it under any policy. */
const HELD = "host-limit-only.iso";

async function open() {
  const { api, calls, transport } = await fakeApi("all");
  render(() => (
    <LiveCategoriesWindow api={api} transport={transport}>
      <AddDialog api={api} transport={transport} isStandalone initial={LINK} findJob={() => undefined} sizeBase={1000} isMac={false} onClose={() => undefined} onAdded={() => undefined} chooseFolder={async () => null} />
    </LiveCategoriesWindow>
  ));
  await settleReads();
  return { api, calls, user: person() };
}

const name = () => screen.getByLabelText("Name") as HTMLInputElement;
const folder = () => screen.getByLabelText("Folder") as HTMLInputElement;
const settled = () => vi.advanceTimersByTimeAsync(NAME_DELAY_MS);

describe("the name clash line of an add row", () => {
  it("says what a taken name becomes, and goes when the name is free again", async () => {
    const { user } = await open();
    await user.type(name(), TAKEN);
    expect(screen.queryByText(/^Will save as/)).toBeNull();

    await settled();
    expect(screen.getByText("Will save as complete-example (1).pdf")).toBeTruthy();

    await user.type(name(), "-2");
    expect(screen.queryByText(/^Will save as/)).toBeNull();
    await settled();
    expect(screen.queryByText(/^Will save as/)).toBeNull();
  });

  it("follows the policy when it changes", async () => {
    const { api, user } = await open();
    await user.type(name(), TAKEN);
    await settled();

    await api.settingsPatch({ "storage.conflict": "skip" });
    await settleReads();
    expect(screen.queryByText(/^Will save as/)).toBeNull();
    await settled();
    expect(screen.getByText("Won't be added: a file has this name")).toBeTruthy();

    await api.settingsPatch({ "storage.conflict": "overwrite" });
    await settleReads();
    await settled();
    expect(screen.getByText(`Will replace ${TAKEN}; the old file goes to the Trash`)).toBeTruthy();
  });

  it("follows the folder, where the file is not", async () => {
    const { calls, user } = await open();
    await user.type(name(), TAKEN);
    await settled();
    expect(screen.getByText(/^Will save as/)).toBeTruthy();

    await user.type(folder(), "/Users/preview/Elsewhere");
    await settled();

    expect(screen.queryByText(/^Will save as/)).toBeNull();
    const asked = calls.filter(([method]) => method === "job.previewNames").map(([, params]) => params);
    expect(asked.at(-1)).toMatchObject({ options: { directory: "/Users/preview/Elsewhere" } });
  });
});

describe("the name clash line and Overwrite", () => {
  const overwrite = () => screen.getByRole("checkbox", { name: "Overwrite" }) as HTMLInputElement;

  it("says the file is replaced once Overwrite is ticked, beside the words under the box, and numbers it again once unticked", async () => {
    const { calls, user } = await open();
    await user.type(name(), TAKEN);
    await settled();

    await user.click(overwrite());
    await settled();

    expect(screen.getByText(`Will replace ${TAKEN}; the old file goes to the Trash`)).toBeTruthy();
    expect(screen.getByText(new RegExp(`^If ${TAKEN} exists in /.+, it goes to the Trash when the download is complete\\.$`))).toBeTruthy();
    const asked = calls.filter(([method]) => method === "job.previewNames").map(([, params]) => params);
    expect(asked.at(-1)).toMatchObject({ inputs: [{ name: TAKEN, conflict: "overwrite" }] });

    await user.click(overwrite());
    await settled();
    expect(screen.queryByText(/^Will replace/)).toBeNull();
    expect(screen.getByText("Will save as complete-example (1).pdf")).toBeTruthy();
  });
});

describe("Overwrite's words beside a line that rules out replacing", () => {
  const overwrite = () => screen.getByLabelText("Overwrite") as HTMLInputElement;

  it("give way when another download holds the name, so the row is numbered and nothing is replaced", async () => {
    const { user } = await open();
    await user.type(name(), HELD);
    await user.click(overwrite());
    await settled();

    expect(screen.getByText("Will save as host-limit-only (1).iso")).toBeTruthy();
    expect(screen.queryByText(/goes to the Trash/)).toBeNull();
  });
});

describe("a line another download's change may have made stale", () => {
  const overwrite = () => screen.getByLabelText("Overwrite") as HTMLInputElement;
  const hint = /^If host-limit-only\.iso exists in .+, it goes to the Trash/;

  it("gives way at once to Overwrite's words when that download is removed, then is asked again", async () => {
    const { api, calls, user } = await open();
    await user.type(name(), HELD);
    await user.click(overwrite());
    await settled();
    expect(screen.getByText("Will save as host-limit-only (1).iso")).toBeTruthy();
    expect(screen.queryByText(hint)).toBeNull();
    const held = (await api.jobList({})).jobs.find((job) => job.name === HELD);
    const askedBefore = calls.filter(([method]) => method === "job.previewNames").length;

    await api.jobRemove({ ids: [held?.id ?? ""] });
    await settleReads();

    expect(screen.queryByText(/^Will save as/)).toBeNull();
    expect(screen.getByText(hint)).toBeTruthy();
    await settled();
    expect(calls.filter(([method]) => method === "job.previewNames").length).toBe(askedBefore + 1);
    expect(screen.queryByText(/^Will save as/)).toBeNull();
    expect(screen.getByText(hint)).toBeTruthy();
  });
});

describe("what a screen reader hears of the name clash lines", () => {
  const live = () => screen.getAllByRole("status").filter((region) => region.getAttribute("aria-live") === "polite" && region.textContent?.includes("Will"));

  it("reads the edited row's line once, from one polite region, after the answer", async () => {
    const { user } = await open();
    await user.type(name(), TAKEN);
    expect(live()).toEqual([]);

    await settled();

    expect(live().map((region) => region.textContent)).toEqual([`${TAKEN}: Will save as complete-example (1).pdf`]);
    expect(screen.getByText("Will save as complete-example (1).pdf").closest("[role=status]")).toBeNull();
  });
});
