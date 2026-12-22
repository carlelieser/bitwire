import { describe, expect, it } from "vitest";

import { LinkError } from "../engine/errors";
import { noResultsText, refusalText, resultsAnnouncement, searchFailureText, titleCount } from "./searchText";

describe("refusalText", () => {
  it("words each limit from its data", () => {
    expect(refusalText({ name: "tooLong", maxBytes: 1_024 })).toBe("That search is too long. A search holds at most 1,024 bytes of text.");
    expect(refusalText({ name: "tooManyWords", max: 16 })).toBe("That search has too many words. A search uses at most 16 words.");
  });
});

describe("searchFailureText", () => {
  it("gives the reason as the engine or the link says it, with one period, and says what the list shows", () => {
    const error = new LinkError({ kind: "notConnected" });

    expect(searchFailureText(error, false)).toBe("Bitwire couldn't search your downloads: Bitwire isn't connected to the engine.");
    expect(searchFailureText(error, true)).toBe("Bitwire couldn't search your downloads: Bitwire isn't connected to the engine. The list shows the results from before.");
    expect(searchFailureText("disk is full", false)).toBe("Bitwire couldn't search your downloads: disk is full.");
  });
});

describe("resultsAnnouncement", () => {
  it("says how many were found", () => {
    expect(resultsAnnouncement(0)).toBe("No results");
    expect(resultsAnnouncement(1)).toBe("1 result");
    expect(resultsAnnouncement(1_204)).toBe("1,204 results");
  });
});

describe("noResultsText", () => {
  it("quotes the query as typed", () => {
    expect(noResultsText("café  ß", false)).toBe('No results for "café  ß"');
    expect(noResultsText("café", true)).toBe('No results for "café" with these filters');
    expect(noResultsText("", true)).toBe("No results with these filters");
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
