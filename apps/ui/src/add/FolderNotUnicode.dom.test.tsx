import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { fakeApi } from "../request/fakeApi";
import { LiveCategoriesWindow } from "../testing/liveCategories";
import { person, settleReads } from "../testing/user";
import { AddDialog } from "./AddDialog";

const SYSTEM = "Your system's download folder has characters in its name that Bitwire can't read. Choose a folder for this download, or set one in Settings → General.";

describe("an add with no folder while the system's download folder can't be used", () => {
  it("says so under the Folder field, keeps the dialog open, and names no path", async () => {
    const { api, transport } = await fakeApi("system-folder-unreadable");
    render(() => (
      <LiveCategoriesWindow api={api} transport={transport}>
        <AddDialog api={api} transport={transport} isStandalone initial="https://files.example/film.mkv" sizeBase={1000} isMac={false} onClose={() => undefined} onAdded={() => undefined} chooseFolder={async () => null} />
      </LiveCategoriesWindow>
    ));
    await settleReads();
    await vi.advanceTimersByTimeAsync(400);

    await person().click(screen.getByRole("button", { name: "Download" }));
    await settleReads();

    const folder = screen.getByLabelText("Folder");
    expect(screen.getByText(SYSTEM)).toBeTruthy();
    expect(folder.getAttribute("aria-describedby")).toBeTruthy();
    expect(screen.queryByRole("alert")?.textContent ?? "").not.toContain("storage.default_dir");
    expect(screen.queryByText(/not valid Unicode/)).toBeNull();
  });
});
