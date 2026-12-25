// A row whose file's path would be too long (FEATURES §5 "Add dialog", P-40):
// a category folder past the bound saves to the download folder and says so,
// and a folder given that the name takes past it marks the row until the
// folder or the name changes.

import { fireEvent, render, screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { MAX_DIRECTORY_BYTES } from "../preview/fakePaths";
import { NEARLY_TOO_LONG } from "../preview/longPathJobs";
import { fakeApi } from "../request/fakeApi";
import { LiveCategoriesWindow } from "../testing/liveCategories";
import { isUnavailable, person, settleReads } from "../testing/user";
import { AddDialog } from "./AddDialog";
import type { AddedJobs } from "./submit";
import { NAME_DELAY_MS } from "./namePreview";
import { PATH_TOO_LONG, PATH_TOO_LONG_REASON } from "./pathRefusal";

const REPORT = "https://files.example/report.pdf";
const DEEP = "https://files.example/backup.deep";

async function open(text: string) {
  const { api, transport } = await fakeApi("long-paths");
  const onAdded = vi.fn<(added: AddedJobs, notice: string | undefined) => void>();
  render(() => (
    <LiveCategoriesWindow api={api} transport={transport}>
      <AddDialog api={api} transport={transport} isStandalone initial={text} sizeBase={1000} isMac={false} onClose={() => undefined} onAdded={onAdded} chooseFolder={async () => null} />
    </LiveCategoriesWindow>
  ));
  await settleReads();
  return { onAdded, user: person() };
}

const folder = () => screen.getByLabelText("Folder") as HTMLInputElement;
const folderMessage = () => document.getElementById("add-folder-message");
const download = () => screen.getByRole("button", { name: "Download" }) as HTMLButtonElement;
const statuses = () => screen.getAllByRole("status").map((status) => status.textContent ?? "");
const settled = () => vi.advanceTimersByTimeAsync(NAME_DELAY_MS);
const paste = (value: string) => fireEvent.input(folder(), { target: { value } });

describe("a row whose category's folder would be too long", () => {
  it("says where it saves instead, as information, and Download adds it there", async () => {
    const { onAdded, user } = await open(DEEP);
    await settled();

    expect(folderMessage()?.textContent).toBe("The Deep archives category's folder path would be too long, so this saves to /Users/preview/Downloads.");
    expect(folderMessage()?.dataset["severity"]).toBe("info");
    expect(folder().placeholder).toBe("/Users/preview/Downloads");
    expect(isUnavailable(download())).toBe(false);
    await user.click(download());
    await settleReads();

    const [added] = onAdded.mock.calls[0] ?? [];
    expect(added?.jobs[0]).toMatchObject({ directory: "/Users/preview/Downloads", folderKept: { reason: "tooLong", category: "deep" } });
  });
});

describe("a row whose folder and name together would be too long", () => {
  it("says so in its status and under the Folder field, counts as a row to change, and keeps Download disabled", async () => {
    await open(REPORT);
    paste(NEARLY_TOO_LONG);
    await settled();

    expect(statuses().join(" ")).toContain(`${PATH_TOO_LONG}${PATH_TOO_LONG_REASON}`);
    expect(folderMessage()?.textContent).toBe(PATH_TOO_LONG_REASON);
    expect(folderMessage()?.getAttribute("role")).toBe("alert");
    expect(folder().getAttribute("aria-invalid")).toBe("true");
    expect(screen.getByText("1 row needs a change before Download.")).toBeTruthy();
    expect(isUnavailable(download())).toBe(true);
  });

  it("lets Download go once the folder is edited", async () => {
    await open(REPORT);
    paste(NEARLY_TOO_LONG);
    await settled();

    paste("/Users/preview/Elsewhere");

    expect(isUnavailable(download())).toBe(false);
    expect(statuses().join(" ")).not.toContain(PATH_TOO_LONG);
    expect(folderMessage()?.textContent).not.toBe(PATH_TOO_LONG_REASON);
  });

  it("lets Download go once the name is edited", async () => {
    const { user } = await open(REPORT);
    paste(NEARLY_TOO_LONG);
    await settled();

    await user.type(screen.getByLabelText("Name"), "r.pdf");

    expect(isUnavailable(download())).toBe(false);
  });

  it("marks the row in the window's words when the add refuses it, never the engine's", async () => {
    const { onAdded, user } = await open(REPORT);
    paste(NEARLY_TOO_LONG);
    await user.click(download());
    await settleReads();

    expect(onAdded).not.toHaveBeenCalled();
    expect(statuses().join(" ")).toContain(PATH_TOO_LONG);
    expect(document.body.textContent).not.toContain("bytes, more than");
    expect(screen.queryByRole("button", { name: "Retry" })).toBeNull();
    expect(isUnavailable(download())).toBe(true);
  });
});

describe("rows of which one has a path too long", () => {
  const SHORT = "https://files.example/a.pdf";
  const LONG = "https://files.example/a-much-longer-name.pdf";
  /** Holds `a.pdf` at the bound exactly, and takes the longer name past it. */
  const EDGE = `/Users/preview/${"d".repeat(MAX_DIRECTORY_BYTES - "/Users/preview/".length - "/a.pdf".length)}`;

  it("takes the person to it with Show next, and unchecking it lets Download add the rest", async () => {
    const { onAdded, user } = await open(`${SHORT}\n${LONG}`);
    paste(EDGE);
    await settled();
    const longRow = screen.getByRole("checkbox", { name: "Add a-much-longer-name.pdf" });
    expect(screen.getByText("1 row needs a change before Download.")).toBeTruthy();
    expect(statuses().filter((status) => status.includes(PATH_TOO_LONG))).toHaveLength(1);

    await user.click(screen.getByRole("button", { name: "Show next" }));
    expect(document.activeElement).toBe(longRow);
    await user.click(longRow);
    expect(isUnavailable(download())).toBe(false);
    await user.click(download());
    await settleReads();

    const [added] = onAdded.mock.calls[0] ?? [];
    expect(added?.jobs.map((job) => job.name)).toEqual(["a.pdf"]);
  });
});
