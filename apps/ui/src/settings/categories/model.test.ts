import { describe, expect, it } from "vitest";

import type { CategoryItem } from "../../categories/list";
import type { CategorySetting } from "../../engine/rpc.gen";
import { plain } from "../../i18n";
import { draftProblems, settingOf, withEntry, withoutEntry } from "./model";

const anime: CategorySetting = { id: "anime", name: "Anime", extensions: ["mkv"], folder: "/Media/Anime" };
const fonts: CategorySetting = { id: "fonts", name: "Fonts", extensions: ["ttf"] };

describe("the category the sheet sends", () => {
  it("has the name trimmed, and no folder when the field is blank", () => {
    expect(settingOf("comics", { name: "  Comics ", extensions: ["cbz"], folder: "  " })).toEqual({ id: "comics", name: "Comics", extensions: ["cbz"] });
  });

  it("has the folder trimmed when there is one", () => {
    expect(settingOf("comics", { name: "Comics", extensions: [], folder: " /Media/Comics " })).toEqual({ id: "comics", name: "Comics", extensions: [], folder: "/Media/Comics" });
  });

  it("has its name in NFC, as the engine requires", () => {
    expect(settingOf("cafe", { name: "Cafe\u0301", extensions: [], folder: "" }).name).toBe("Caf\u00e9");
  });
});

describe("a draft", () => {
  it("has a problem for the name the engine would refuse, and none for a folder, which is the engine's to judge", () => {
    const others: CategoryItem[] = [{ id: "video", name: "Video", extensions: [], isBuiltin: true }];

    const found = draftProblems({ name: "video", extensions: [], folder: "relative" }, others);

    expect(plain(found.name ?? "")).toBe("A category named Video already exists.");
    expect(Object.keys(found)).toEqual(["name"]);
    expect(draftProblems({ name: "Clips", extensions: [], folder: "C:\\x" }, others)).toEqual({});
  });
});

describe("a list with a change", () => {
  it("replaces the entry of the id and keeps the order", () => {
    expect(withEntry([anime, fonts], { ...anime, name: "Shows" })).toEqual([{ ...anime, name: "Shows" }, fonts]);
  });

  it("adds an entry whose id is new after the last", () => {
    expect(withEntry([anime], fonts)).toEqual([anime, fonts]);
  });

  it("drops the entry of the id", () => {
    expect(withoutEntry([anime, fonts], "anime")).toEqual([fonts]);
  });
});
