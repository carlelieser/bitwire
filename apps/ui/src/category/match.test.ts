import { describe, expect, it } from "vitest";

import builtinTable from "../../../../api/builtin-categories.json";
import sharedCases from "../../../../api/category-cases.json";
import { type CategoryItem, itemsOf } from "../categories/list";
import type { CategorySetting } from "../engine/rpc.gen";
import { assignCategory, categoryChoices, categoryFolder, categoryName } from "./match";

const BUILTIN: CategorySetting[] = builtinTable.map(({ id, name, extensions }) => ({ id, name, extensions }));
const DEFAULTS = itemsOf(BUILTIN, []);
const ANIME: CategorySetting = { id: "anime", name: "Anime", extensions: ["mkv"], folder: "/media/anime" };

interface SharedCase {
  about: string;
  name: string;
  mediaType?: string;
  userCategories?: { id: string; name: string; extensions: string[] }[];
  expected: string;
}
const cases: SharedCase[] = sharedCases;

const assigned = (name: string, mediaType?: string, lists: readonly CategoryItem[] = DEFAULTS) => assignCategory(name, mediaType, lists);

// The engine's own tests (crates/bw-core/tests/category_cases.rs and builtin_categories.rs) run these cases and this table.
describe("the table the engine is checked against", () => {
  it("sorts each listed extension, in any case, into its category", () => {
    for (const { id, extensions } of builtinTable) {
      for (const extension of extensions) {
        expect(assigned(`file.${extension.toUpperCase()}`), extension).toBe(id);
      }
    }
  });

  it("sorts each listed media type, a star standing for any rest, a name without an extension", () => {
    for (const { id, mediaTypes } of builtinTable) {
      for (const mediaType of mediaTypes) {
        expect(assigned("download", mediaType.replace("*", "example")), mediaType).toBe(id);
      }
    }
  });
});

describe("the cases shared with the engine", () => {
  it("sorts every case as listed", () => {
    for (const { about, name, mediaType, userCategories, expected } of cases) {
      const user = (userCategories ?? []).map(({ id, name: label, extensions }) => ({ id, name: label, extensions }));
      expect(assigned(name, mediaType, itemsOf(BUILTIN, user)), `${about}: ${JSON.stringify(name)} ${mediaType}`).toBe(expected);
    }
  });
});

describe("what the window shows", () => {
  const lists = itemsOf(BUILTIN.map((entry) => (entry.id === "documents" ? { ...entry, name: "Papers" } : entry)), [ANIME]);

  it("names a category as the settings do, the spec's name only for a built-in one they do not list", () => {
    const partial = itemsOf(BUILTIN.filter((entry) => entry.id !== "audio"), []);

    expect([categoryName("documents", lists), categoryName("disk_images", lists), categoryName("anime", lists), categoryName("gone", lists)]).toEqual(["Papers", "Disk images", "Anime", "gone"]);
    expect(categoryName("audio", partial)).toBe("Audio");
  });

  it("matches a built-in category by the extensions the settings give it", () => {
    const edited = itemsOf(BUILTIN.map((entry) => (entry.id === "documents" ? { ...entry, extensions: ["pdf", "tex"] } : entry)), []);

    expect([assignCategory("paper.tex", undefined, edited), assignCategory("paper.txt", undefined, edited)]).toEqual(["documents", "other"]);
  });

  it("lists the built-in categories in their order by the settings' names, then the person's", () => {
    expect(categoryChoices(lists).map((choice) => choice.id)).toEqual([...builtinTable.map((entry) => entry.id), "anime"]);
    expect(categoryChoices(lists)[0]).toEqual({ id: "documents", name: "Papers" });
  });

  it("puts a category without a folder of its own in a folder of its name in the download folder, in the separator the folder uses", () => {
    expect(categoryFolder("anime", lists, "/Users/me/Downloads")).toBe("/media/anime");
    expect(categoryFolder("documents", lists, "/Users/me/Downloads/")).toBe("/Users/me/Downloads/Papers");
    expect(categoryFolder("disk_images", lists, "C:\\Users\\me\\Downloads")).toBe("C:\\Users\\me\\Downloads\\Disk images");
    expect(categoryFolder("gone", lists, "/Users/me/Downloads")).toBeUndefined();
  });
});
