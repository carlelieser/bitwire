// The fake engine's free space on the download folder's volume, as the
// scenario plans it.

import type { FreeSpaceResult } from "../engine/rpc.gen";
import { refused } from "./refusals";
import type { Scenario } from "./scenario";

const VOLUME = "Macintosh HD";

/** What `fs.freeSpace` answers with `space`: the bytes free, or the refusal of a volume that cannot be read. */
export function freeSpace(space: Scenario["space"]): FreeSpaceResult {
  if (space.kind === "unreadable") {
    throw refused({ kind: "storage", storage: "other" }, "free_space failed: the volume could not be read");
  }
  return { freeBytes: space.freeBytes, volume: VOLUME };
}
