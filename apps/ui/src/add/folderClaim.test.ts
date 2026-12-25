import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import type { JobView } from "../engine/rpc.gen";
import { plain } from "../i18n";
import { folderClaimOf, folderClaimText, folderClaimWords } from "./folderClaim";

const TORRENT = "01BX5ZZKBKACTAV9WEVGEMMVR1";

function refusal(path: string): EngineError {
  return new EngineError({ code: 1104, message: "inside", data: { kind: "invalid_input", field: "directory", path, jobId: TORRENT } });
}

describe("a folder inside a torrent's folder", () => {
  it("is the shared Folder field's for options.directory, and a row's for the row it names", () => {
    expect(folderClaimOf(refusal("options.directory"))).toEqual({ torrent: TORRENT });
    expect(folderClaimOf(refusal("inputs[2]"))).toEqual({ torrent: TORRENT, entry: 2 });
  });

  it("is no folder claim when the refusal names no job, as a folder too long does", () => {
    const tooLong = new EngineError({ code: 1104, message: "long", data: { kind: "invalid_input", field: "directory", path: "options.directory", size: { bytes: 5000, maxBytes: 4096 } } });

    expect(folderClaimOf(tooLong)).toBeUndefined();
  });

  it("names the torrent, set apart from the words around it", async () => {
    const api = { jobGet: async () => ({ name: "Album" }) as JobView };

    const text = await folderClaimWords(api, { torrent: TORRENT });

    expect(plain(text)).toBe("This folder is inside the folder of Album, which holds that download's files. Choose another folder.");
  });

  it("says another download when the torrent's job can't be read, and never fails", async () => {
    const api = { jobGet: async (): Promise<JobView> => Promise.reject(new Error("gone")) };

    const text = await folderClaimWords(api, { torrent: TORRENT });

    expect(text).toEqual(folderClaimText(undefined));
    expect(plain(text)).toContain("the folder of another download,");
  });
});
