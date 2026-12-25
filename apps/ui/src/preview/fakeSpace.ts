// The free space the preview's engine answers for a download's folder.

import type { FreeSpaceResult } from "../engine/rpc.gen";
import { refused } from "./refusals";
import type { SpacePlan } from "./scenario";

const VOLUME = "Macintosh HD";

/** What `fs.freeSpace` answers under `space`: the volume's free bytes, or the engine's refusal when it cannot read them. */
export function freeSpace(space: SpacePlan): FreeSpaceResult {
  if (space.kind === "unreadable") {
    throw refused({ kind: "storage", storage: "other" }, "free_space failed: the volume could not be read");
  }
  return { freeBytes: space.freeBytes, volume: VOLUME };
}
