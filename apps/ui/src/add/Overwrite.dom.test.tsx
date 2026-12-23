import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { fakeApi } from "../request/fakeApi";
import { person, settleReads } from "../testing/user";
import { AddDialog } from "./AddDialog";

const LINK = "https://files.example/quarterly";

async function open(initial = LINK) {
  const { api, calls, transport } = await fakeApi("file-conflicts");
  const added: { jobs: JobView[]; notice: string | undefined }[] = [];
  render(() => (
    <AddDialog api={api} transport={transport} isStandalone={false} initial={initial} findJob={() => undefined} sizeBase={1000} isMac={false} onClose={() => undefined} onAdded={({ jobs }, notice) => added.push({ jobs, notice })} chooseFolder={async () => null} />
  ));
  await settleReads();
  return { user: person(), calls, added };
}

const name = () => screen.getByLabelText("Name") as HTMLInputElement;
const overwrite = () => screen.getByRole("checkbox", { name: "Overwrite" }) as HTMLInputElement;
const download = () => screen.getByRole("button", { name: "Download" });
const sent = (calls: [string, unknown][]) => calls.filter(([method]) => method === "job.add").map(([, params]) => params);

describe("Overwrite in the add dialog", () => {
  it("waits for a typed name, and says so", async () => {
    const { user } = await open();

    expect(overwrite().disabled).toBe(true);
    expect(screen.getByText("Type the name of the file to replace.")).toBeTruthy();

    await user.type(name(), "report.pdf");
    expect(overwrite().disabled).toBe(false);
    expect(screen.queryByText("Type the name of the file to replace.")).toBeNull();
  });

  it("replaces the file of the typed name when checked with the pointer, and says which file", async () => {
    const { user, calls, added } = await open();
    await user.type(name(), "report.pdf");

    await user.click(overwrite());
    expect(screen.getByText("If report.pdf exists in the folder it is saved to, it goes to the Trash when the download is complete.")).toBeTruthy();
    await user.click(download());
    await settleReads();

    expect(sent(calls)).toMatchObject([{ inputs: [{ input: LINK, name: "report.pdf", options: { conflict: "overwrite" } }] }]);
    expect(added[0]?.jobs.map((job) => [job.name, job.conflict])).toEqual([["report.pdf", "overwrite"]]);
    expect(added[0]?.notice).toBeUndefined();
  });

  it("is checked with the keyboard, and unchecked again, sending no policy", async () => {
    const { user, calls } = await open();
    await user.type(name(), "report.pdf");

    overwrite().focus();
    await user.keyboard(" ");
    expect(overwrite().checked).toBe(true);
    await user.keyboard(" ");
    expect(overwrite().checked).toBe(false);
    await user.click(download());
    await settleReads();

    expect(sent(calls)).toMatchObject([{ inputs: [{ input: LINK, name: "report.pdf" }] }]);
    expect(JSON.stringify(sent(calls))).not.toContain("overwrite");
  });

  it("lets go of the choice when the name is cleared, and does not bring it back with a new name", async () => {
    const { user } = await open();
    await user.type(name(), "report.pdf");
    await user.click(overwrite());

    await user.clear(name());
    expect(overwrite().checked).toBe(false);
    expect(overwrite().disabled).toBe(true);
    await user.type(name(), "other.pdf");

    expect(overwrite().checked).toBe(false);
  });
});

describe("what Overwrite says to a screen reader", () => {
  it("arrives in a status region that was on the page before the box was ticked", async () => {
    const { user } = await open();
    await user.type(name(), "report.pdf");
    const region = overwrite().closest(".bw-field")?.querySelector('[role="status"]');

    expect(region?.textContent).toBe("");
    await user.click(overwrite());

    expect(region?.textContent).toContain("If report.pdf exists in the folder it is saved to, it goes to the Trash when the download is complete.");
    expect(overwrite().getAttribute("aria-describedby")).toBe("add-overwrite-message");
  });
});

describe("a name a file has, under the Skip policy", () => {
  it("leaves the row out and says so, naming the file, without adding a job", async () => {
    const { user, added } = await open();
    await user.type(name(), "report.pdf");

    await user.click(download());
    await settleReads();

    expect(added).toEqual([{ jobs: [], notice: "Skipped report.pdf: a file has this name." }]);
  });
});

describe("Overwrite among several rows", () => {
  it("marks the row on the list, selected or not", async () => {
    const { user } = await open(`${LINK}\n${LINK}-two`);
    await user.click(screen.getByText("quarterly"));
    await user.type(name(), "report.pdf");
    await user.click(overwrite());
    expect(screen.getByText("Overwrite is on: an existing report.pdf is replaced.")).toBeTruthy();

    await user.click(screen.getByText("quarterly-two"));

    expect(screen.getByText("Overwrite is on: an existing report.pdf is replaced.")).toBeTruthy();
    expect(screen.getAllByText(/Overwrite is on/)).toHaveLength(1);
  });

  it("marks nothing for a single row, where the checkbox shows", async () => {
    const { user } = await open();
    await user.type(name(), "report.pdf");
    await user.click(overwrite());

    expect(screen.queryByText(/Overwrite is on/)).toBeNull();
  });
});
