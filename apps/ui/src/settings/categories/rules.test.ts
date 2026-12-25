import { describe, expect, it } from "vitest";

import type { CategoryItem } from "../../categories/list";
import { plain, type Sentence } from "../../i18n";
import { applyTags, folderProblem, nameProblem, newCategoryId, normalizeExtension, sharedExtensions } from "./rules";

const item = (name: string, extensions: string[] = []): CategoryItem => ({ id: name.toLowerCase(), name, extensions, isBuiltin: false });

describe("an extension as typed", () => {
  it.each([
    [".PDF", "pdf"],
    ["..Tar", "tar"],
    [" mkv ", "mkv"],
    ["7z", "7z"],
  ])("%j is %j", (word, extension) => {
    expect(normalizeExtension(word)).toBe(extension);
  });

  it.each(["", ".", "tar.gz", "a-b", "é", "a".repeat(17)])("%j is none", (word) => {
    expect(normalizeExtension(word)).toBeUndefined();
  });
});

describe("a tag list that changed", () => {
  it("keeps each extension once, in the order given, without dots or capitals", () => {
    expect(applyTags(["pdf", ".PDF", "Doc"])).toEqual({ extensions: ["pdf", "doc"] });
  });

  it("leaves a word that is no extension out and names the first", () => {
    const tags = applyTags(["pdf", "a-b", "c d"]);

    expect(tags.extensions).toEqual(["pdf"]);
    expect(tags.problem).toBe(`"a-b" isn't a file extension. Use letters and digits, up to 16.`);
  });

  it("keeps the first 64 and says it is the most", () => {
    const tags = applyTags(Array.from({ length: 65 }, (_, count) => `e${count}`));

    expect(tags.extensions).toHaveLength(64);
    expect(tags.problem).toBe("Keep at most 64 extensions.");
  });
});

describe("a name", () => {
  it("is 1 to 64 characters, counted as characters and not bytes", () => {
    expect(nameProblem("", [])).toBe("Use 1 to 64 characters.");
    expect(nameProblem("   ", [])).toBe("Use 1 to 64 characters.");
    expect(nameProblem("é".repeat(64), [])).toBeUndefined();
    expect(nameProblem("a".repeat(65), [])).toBe("Use 1 to 64 characters.");
  });

  it.each(["a/b", "a\\b", "bad.", "bad. ", "a\u0007b", "CON", "nul.txt", "COM3", "lpt9 ", "COM0", "LPT\u00b2", "CONIN$", "conout$.log", "REPORT~1", ".", ".."])("is refused when %j cannot be a folder's name", (name) => {
    expect(nameProblem(name, [])).toMatch(/^This can't be a folder's name/);
  });

  it("is refused when another category has it, ignoring case and compared in NFC", () => {
    const others = [item("Café")];

    expect(plain(nameProblem("CAFE\u0301", others) ?? "")).toBe("A category named Café already exists.");
    expect(nameProblem("Cafes", others)).toBeUndefined();
  });

  it("puts the other category's name through the catalogue as a value, marks and all", () => {
    const found = nameProblem("clips", [item("\u202EClips\u202C")]);

    expect(typeof found).toBe("object");
    expect((found as Sentence).parts.filter((part) => part.isValue).map((part) => part.text)).toEqual(["\u202EClips\u202C"]);
  });

  it("names the exact-case clash the same way", () => {
    expect(plain(nameProblem("Video", [item("Video")]) ?? "")).toBe("A category named Video already exists.");
  });
});

describe("a folder", () => {
  it("may be blank or a full path", () => {
    expect(folderProblem("", "MacIntel")).toBeUndefined();
    expect(folderProblem("  ", "Win32")).toBeUndefined();
    expect(folderProblem("/Volumes/Media", "MacIntel")).toBeUndefined();
    expect(folderProblem("/mnt/media", "Linux x86_64")).toBeUndefined();
    expect(folderProblem("C:\\Media", "Win32")).toBeUndefined();
    expect(folderProblem("D:/Media", "Win32")).toBeUndefined();
    expect(folderProblem("\\\\nas\\media", "Win32")).toBeUndefined();
  });

  it("is refused when it is not a full path, in words that do not say it is missing", () => {
    expect(folderProblem("Media/Anime", "MacIntel")).toBe("Enter a full path.");
    expect(folderProblem("Media\\Anime", "Win32")).toBe("Enter a full path.");
  });

  it("follows the platform: a drive path is no full path off Windows, and a root path is none on Windows", () => {
    expect(folderProblem("C:\\Media", "MacIntel")).toBe("Enter a full path.");
    expect(folderProblem("C:\\Media", "Linux x86_64")).toBe("Enter a full path.");
    expect(folderProblem("/Volumes/Media", "Win32")).toBe("Enter a full path.");
  });
});

describe("the id of a new category", () => {
  it("is its name in lowercase letters, digits, and hyphens", () => {
    expect(newCategoryId("Comic Books & Manga", new Set())).toBe("comic-books-manga");
    expect(newCategoryId("Café", new Set())).toBe("cafe");
  });

  it("is made unique among the taken ids, built-in ones included", () => {
    expect(newCategoryId("Audio", new Set(["audio"]))).toBe("audio-2");
    expect(newCategoryId("Audio", new Set(["audio", "audio-2"]))).toBe("audio-3");
  });

  it("falls back to category for a name with no letter or digit, and is at most 64 characters", () => {
    expect(newCategoryId("日本語", new Set())).toBe("category");
    expect(newCategoryId("x".repeat(64), new Set()).length).toBeLessThanOrEqual(64);
  });
});

describe("extensions another category lists", () => {
  it("names each category and the extensions it shares", () => {
    const others = [item("Video", ["mp4", "mkv"]), item("Anime", ["mkv"]), item("Fonts", ["ttf"])];

    expect(sharedExtensions(["mkv", "pdf"], others)).toEqual([
      { name: "Video", extensions: ["mkv"] },
      { name: "Anime", extensions: ["mkv"] },
    ]);
  });
});
