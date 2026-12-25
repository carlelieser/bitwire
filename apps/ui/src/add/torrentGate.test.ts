// Torrents while this build has none (FEATURES F-2.10, P-38): which lines the
// dialog marks itself, and which rows the engine's refusal names.

import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import { checking, isTorrentInput, toAdd } from "./model";
import { AddFailure } from "./submit";
import { torrentRows } from "./torrentGate";

const MAGNET = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567";
const LINK = "https://a.example/x.iso";

const refusal = (data: object) => new EngineError({ code: 1104, message: "torrents are not available in this build", data: { kind: "invalid_input", ...data } });

describe("torrent lines", () => {
  it("are magnet links and local .torrent files, never a web link", () => {
    expect(["MAGNET:?xt=urn:btih:abc", MAGNET, "/Users/me/Album.TORRENT", "C:\\Downloads\\a.torrent"].map(isTorrentInput)).toEqual([true, true, true, true]);
    expect(["https://a.example/a.torrent", "/Users/me/a.torrent.zip", LINK].map(isTorrentInput)).toEqual([false, false, false]);
  });

  it("start unchecked and not available, so only the other rows are sent", () => {
    const row = checking(MAGNET);

    expect(row.status).toEqual({ kind: "unavailable" });
    expect(toAdd([row, checking(LINK)]).map((entry) => entry.input)).toEqual([LINK]);
  });
});

describe("the engine's refusal of torrents", () => {
  it("names every row its data.inputs lists", () => {
    const rows = ["https://a.example/0", "https://a.example/1", "https://a.example/2", "https://a.example/3"].map((input) => checking(input));

    const named = torrentRows(new AddFailure(refusal({ detail: "torrents_unavailable", inputs: [1, 3] }), rows));

    expect(named).toEqual(["https://a.example/1", "https://a.example/3"]);
  });

  it("is told apart from every other refusal", () => {
    expect(torrentRows(new AddFailure(refusal({ field: "category" }), [checking(LINK)]))).toBeUndefined();
    expect(torrentRows(new Error("boom"))).toBeUndefined();
  });
});
