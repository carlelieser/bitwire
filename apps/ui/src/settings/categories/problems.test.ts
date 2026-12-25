import { describe, expect, it } from "vitest";

import { EngineError, LinkError, unknownOutcome } from "../../engine/errors";
import type { CategorySetting, ErrorData } from "../../engine/rpc.gen";
import { aboutOther, problemOf } from "./problems";

const fonts: CategorySetting = { id: "fonts", name: "Fonts" };
const anime: CategorySetting = { id: "anime", name: "Anime" };
const lists = { builtin: [{ id: "documents", name: "Documents" }], user: [fonts, anime] };

function refusal(data: ErrorData, message = "the engine's own words"): EngineError {
  return new EngineError({ code: 1104, message, data });
}

describe("a refused category setting", () => {
  it.each([
    ["name", /^The engine didn't accept this name/],
    ["extensions", /^The engine didn't accept these extensions/],
    ["folder", /^Choose a folder that exists/],
  ] as const)("lands on the %s of the category at the index in the path, worded from the field", (leaf, words) => {
    const problem = problemOf(refusal({ kind: "invalid_input", field: "categories.user", path: `categories.user[1].${leaf}` }), lists, "user");

    expect(problem).toMatchObject({ list: "user", id: "anime", leaf });
    expect(problem.text).toMatch(words);
    expect(problem.text).not.toContain("the engine's own words");
  });

  it("reads the index in the list the field names, which is not always the list that was changed", () => {
    const error = refusal({ kind: "invalid_input", field: "categories.user", path: "categories.user[0].name" });

    expect(problemOf(error, lists, "builtin")).toMatchObject({ list: "user", id: "fonts", leaf: "name" });
  });

  it("reads a built-in list's index in the built-in list", () => {
    const error = refusal({ kind: "invalid_input", field: "categories.builtin", path: "categories.builtin[0].folder" });

    expect(problemOf(error, lists, "builtin")).toMatchObject({ list: "builtin", id: "documents", leaf: "folder" });
  });

  it("is about the list when the path names no place", () => {
    const error = refusal({ kind: "invalid_input", field: "categories.user", path: "categories.user" });

    expect(problemOf(error, lists, "user")).toEqual({ list: "user", text: "The engine didn't accept your categories. There can be at most 64." });
  });

  it("is about the category as a whole when the path names a field the window has no sentence for", () => {
    const error = refusal({ kind: "invalid_input", field: "categories.user", path: "categories.user[0].id" }, "categories.user[0].id repeats another category's id");

    expect(problemOf(error, lists, "user")).toEqual({ list: "user", id: "fonts", name: "Fonts", text: "categories.user[0].id repeats another category's id" });
  });

  it("words a setting a variable, a flag, or the policy fixes from its layer, whatever the engine said", () => {
    const error = refusal({ kind: "invalid_input", locked: { key: "categories.user", layer: "policy" } }, "categories.user is set by /etc/x");

    expect(problemOf(error, lists, "user")).toEqual({ list: "user", text: "Set by your organization's policy." });
  });

  it("is typed unknown, with the unknown-outcome words, when the connection closed before the engine answered", () => {
    const lost = new LinkError({ kind: "closed", cause: "reset", outcome: "unknown" });

    expect(problemOf(lost, lists, "user")).toEqual({ list: "user", text: unknownOutcome(), isUnknown: true });
  });

  it("keeps the engine's message for a refusal it cannot place", () => {
    expect(problemOf(new Error("The engine connection closed: gone."), lists, "user")).toEqual({ list: "user", text: "The engine connection closed: gone." });
  });
});

describe("a refusal about a category other than the one being worked on", () => {
  it.each([
    ["name", "The name of Anime isn't one the engine accepts."],
    ["extensions", "The extensions of Anime aren't ones the engine accepts."],
    ["folder", "The folder of Anime doesn't exist, or Bitwire can't write to it."],
  ] as const)("names the category and what is wrong with its %s, from the data", (leaf, sentence) => {
    const problem = problemOf(refusal({ kind: "invalid_input", field: "categories.user", path: `categories.user[1].${leaf}` }), lists, "user");

    expect(aboutOther(problem)).toBe(sentence);
  });

  it("keeps the words of a refusal that names no category or no field", () => {
    const locked = problemOf(refusal({ kind: "invalid_input", locked: { key: "categories.user", layer: "policy" } }), lists, "user");

    expect(aboutOther(locked)).toBe("Set by your organization's policy.");
  });
});
