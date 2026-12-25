// The detail pane's line under the folder of a job that category sorting
// left out of its category's folder, which was too long (P-40).

import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { CategoriesProvider } from "../categories/context";
import { FALLBACK_CATEGORIES, itemsOf, DEFAULT_BUILTIN } from "../categories/list";
import type { FolderKept, JobView } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import { recordingEngine, rowOf } from "../testing/signIn";
import { Overview } from "./Overview";

/** The window's live list, with a category of the person's. */
const LIVE = { ...FALLBACK_CATEGORIES, isLoaded: true, items: itemsOf(DEFAULT_BUILTIN, [{ id: "deep", name: "Deep archives", extensions: ["deep"] }]) };

function show(folderKept?: FolderKept) {
  const entry: JobView = { ...job("j1", { state: "complete" }), directory: "/Users/preview/Downloads", ...(folderKept === undefined ? {} : { folderKept }) };
  render(() => (
    <CategoriesProvider value={() => LIVE}>
      <Overview api={recordingEngine().api} row={rowOf(entry)} detail={undefined} queueName={undefined} onReveal={() => undefined} sizeBase={1000} isDisabled={false} onCommand={() => undefined} />
    </CategoriesProvider>
  ));
}

describe("the folder of a job category sorting left where it was", () => {
  it("says why, by the category's label", () => {
    show({ reason: "tooLong", category: "documents" });

    expect(screen.getByText("Saved here: the Documents category's folder path would be too long.")).toBeTruthy();
    expect(screen.getByText("/Users/preview/Downloads")).toBeTruthy();
  });

  it("names a category of the person's by the label the window's list gives it", () => {
    show({ reason: "tooLong", category: "deep" });

    expect(screen.getByText("Saved here: the Deep archives category's folder path would be too long.")).toBeTruthy();
  });

  it("names a category that is gone by its id", () => {
    show({ reason: "tooLong", category: "retired" });

    expect(screen.getByText("Saved here: the retired category's folder path would be too long.")).toBeTruthy();
  });

  it("says nothing of a job in the folder sorting chose", () => {
    show();

    expect(screen.queryByText(/^Saved here/)).toBeNull();
  });
});
