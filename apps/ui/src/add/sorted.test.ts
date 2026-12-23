import { describe, expect, it } from "vitest";

import builtinTable from "../../../../api/builtin-categories.json";
import { type LiveCategories, itemsOf } from "../categories/list";
import { checking, type Entry } from "./model";
import { folderShare, sortedFolders as foldersOf } from "./sorted";
import { sumOf } from "./tally";

const settings = (isSorting: boolean): LiveCategories => ({
  items: itemsOf(builtinTable.map(({ id, name, extensions }) => ({ id, name, extensions })), [{ id: "anime", name: "Anime", extensions: ["mkv"], folder: "/media/anime" }]),
  isLoaded: true,
  isSorting,
  downloadFolder: "/Users/me/Downloads",
});

/** The folders of `entries`, as the dialog keeps their shares. */
const sortedFolders = (entries: readonly Entry[], categories: LiveCategories) => foldersOf(sumOf(entries.map((entry) => folderShare(entry, categories))), categories);

const row = (name: string): Entry => ({ ...checking(`https://a.example/${name}`), status: { kind: "ready", probe: { hasRanges: true } } });

describe("sortedFolders", () => {
  it("is none while sorting is off or the settings are not read", () => {
    expect(sortedFolders([row("a.pdf")], settings(false))).toBeUndefined();
    expect(sortedFolders([row("a.pdf")], { ...settings(true), isLoaded: false })).toBeUndefined();
  });

  it("gives a row its category's own folder, else a folder of its name in the download folder", () => {
    expect(sortedFolders([row("a.mkv")], settings(true))).toEqual({ folders: ["/media/anime"], names: ["Anime"] });
    expect(sortedFolders([row("a.pdf")], settings(true))).toEqual({ folders: ["/Users/me/Downloads/Documents"], names: ["Documents"] });
  });

  it("follows a category chosen for the row, not what the rules give", () => {
    expect(sortedFolders([{ ...row("a.mkv"), category: "archives" }], settings(true))).toEqual({ folders: ["/Users/me/Downloads/Archives"], names: ["Archives"] });
  });

  it("goes by the name the engine saves under, so a trailing space or dot or a link ending in a slash sorts as the engine does", () => {
    expect(sortedFolders([{ ...row("a.pdf"), name: "a.pdf " }], settings(true))?.names).toEqual(["Documents"]);
    expect(sortedFolders([row("a.mkv.")], settings(true))?.names).toEqual(["Anime"]);
    expect(sortedFolders([row("a.zip/")], settings(true))).toEqual({ folders: ["/Users/me/Downloads/Other"], names: ["Other"] });
  });

  it("says nothing while the probe of a row to be added is still naming it", () => {
    const naming = checking("https://a.example/a.pdf");

    expect(sortedFolders([row("b.pdf"), naming], settings(true))).toBeUndefined();
    expect(sortedFolders([row("b.pdf"), { ...naming, isChecked: false }], settings(true))?.names).toEqual(["Documents"]);
  });

  it("lists each folder and name once, for the rows to be added only", () => {
    const rows = [row("a.pdf"), row("b.txt"), row("c.mkv"), { ...row("d.zip"), isChecked: false }];

    expect(sortedFolders(rows, settings(true))).toEqual({ folders: ["/Users/me/Downloads/Documents", "/media/anime"], names: ["Documents", "Anime"] });
  });
});
