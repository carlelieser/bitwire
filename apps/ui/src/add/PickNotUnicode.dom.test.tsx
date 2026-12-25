import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { fakeApi } from "../request/fakeApi";
import { describedBy } from "../testing/described";
import { LiveCategoriesWindow } from "../testing/liveCategories";
import { person, settleReads } from "../testing/user";
import { AddDialog } from "./AddDialog";

const SAID = "This folder's name, or the name of a folder above it, has characters Bitwire can't read. Choose another folder, or rename it.";

describe("the add dialog's folder picker giving a folder whose path isn't valid text (#617, P-146)", () => {
  it("says so under the Folder field, keeps the folder typed before, and keeps the dialog open", async () => {
    const { api, transport } = await fakeApi("category-field");
    const closed: true[] = [];
    render(() => (
      <LiveCategoriesWindow api={api} transport={transport}>
        <AddDialog api={api} transport={transport} isStandalone initial="https://files.example/film.mkv" sizeBase={1000} isMac={false} onClose={() => closed.push(true)} onAdded={() => undefined} chooseFolder={async () => ({ kind: "not_unicode" })} />
      </LiveCategoriesWindow>
    ));
    await settleReads();
    const user = person();
    const folder = screen.getByLabelText("Folder") as HTMLInputElement;
    await user.type(folder, "/Users/ada/Films");

    await user.click(screen.getByRole("button", { name: "Choose…" }));
    await settleReads();

    expect(describedBy(folder)).toContain(SAID);
    expect(folder.value).toBe("/Users/ada/Films");
    expect(screen.getByRole("button", { name: "Download" })).toBeTruthy();
    expect(closed).toEqual([]);
  });
});
