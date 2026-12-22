import { describe, expect, it } from "vitest";

import { LinkError } from "../engine/errors";
import { noResultsText, refusalText, searchFailureText, titleCount } from "./searchText";

describe("refusalText", () => {
  it("words each limit from its data", () => {
    expect(refusalText({ name: "tooLong", maxBytes: 1_024 })).toBe("That search is too long. A search holds at most 1,024 bytes of text.");
    expect(refusalText({ name: "tooManyWords", max: 16 })).toBe("That search has too many words. A search uses at most 16 words.");
  });
});

describe("searchFailureText", () => {
  it("gives the reason as the engine or the link says it", () => {
    expect(searchFailureText(new LinkError({ kind: "notConnected" }))).toBe("Bitwire couldn't search your downloads: Bitwire isn't connected to the engine.");
  });
});

describe("noResultsText", () => {
  it("quotes the query as typed", () => {
    expect(noResultsText("café  ß")).toBe('No results for "café  ß"');
  });
});

describe("titleCount", () => {
  it("shows the matches against the view's jobs while searching", () => {
    expect(titleCount(undefined, 1_284)).toBe("1,284");
    expect(titleCount(12, 1_284)).toBe("12 of 1,284");
    expect(titleCount(12, undefined)).toBe("12");
    expect(titleCount(undefined, undefined)).toBeUndefined();
  });
});
