import { describe, expect, it } from "vitest";

import builtinTable from "../../../../api/builtin-categories.json";
import { type CategoryItem, itemsOf } from "../categories/list";
import type { CategorySetting } from "../engine/rpc.gen";
import { assignCategory, categoryChoices, categoryFolder, categoryName, OTHER } from "./match";

const BUILTIN: CategorySetting[] = builtinTable.map(({ id, name, extensions }) => ({ id, name, extensions }));
const DEFAULTS = itemsOf(BUILTIN, []);
const ANIME: CategorySetting = { id: "anime", name: "Anime", extensions: ["mkv"], folder: "/media/anime" };

const assigned = (name: string, mediaType?: string, lists: readonly CategoryItem[] = DEFAULTS) => assignCategory(name, mediaType, lists);

// The engine's own tests (crates/bw-core/tests/categories.rs and builtin_categories.rs) run these cases and this table.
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

describe("the engine's cases", () => {
  it("goes by the extension, the last one", () => {
    const cases = [["film.MKV", "video"], ["report.pdf", "documents"], ["backup.tar.gz", "archives"], ["song.flac", "audio"], ["photo.png", "images"], ["setup.exe", "programs"], ["ubuntu.iso", "disk_images"]];
    for (const [name, expected] of cases) {
      expect(assigned(name as string), name).toBe(expected);
    }
  });

  it("goes by the media type without parameters and in any case when the name has no known extension", () => {
    const cases = [
      ["report", "application/pdf", "documents"],
      ["report", "Application/PDF; charset=binary", "documents"],
      ["clip", "video/x-matroska", "video"],
      ["sheet", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", "documents"],
      ["data.unknown", "application/zip", "archives"],
    ];
    for (const [name, mediaType, expected] of cases) {
      expect(assigned(name as string, mediaType), mediaType).toBe(expected);
    }
  });

  it("sorts the name the engine saves the file under: no trailing dots or spaces, no control characters, the last path component, cut at 255 bytes", () => {
    const cases: [string, string][] = [["report.pdf ", "documents"], ["movie.mkv.", "video"], ["  clip.mp4", "video"], ["pa\u0000per.pdf", "documents"], ["a/b/photo.png", "images"], [`${"a".repeat(300)}.zip`, OTHER]];
    for (const [name, expected] of cases) {
      expect(assigned(name), name).toBe(expected);
    }
  });

  it("lets the extension win over the media type", () => {
    expect(assigned("setup.exe", "application/pdf")).toBe("programs");
  });

  it("puts a file no category claims in Other, and sorts nothing by the types servers send for every file", () => {
    const cases: [string, string | undefined][] = [["README", undefined], [".profile", undefined], ["notes.unknown", "application/octet-stream"], ["page", "not a media type"], ["download", "text/plain"], ["library", "application/java-archive"], ["slides.key", undefined], ["trailing.", undefined]];
    for (const [name, mediaType] of cases) {
      expect(assigned(name, mediaType), name).toBe(OTHER);
    }
  });

  it("matches the person's categories before the built-in ones, by extension only", () => {
    const lists = itemsOf(BUILTIN, [ANIME]);

    expect(assigned("episode.mkv", undefined, lists)).toBe("anime");
    expect(assigned("clip", "video/mp4", lists)).toBe("video");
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
