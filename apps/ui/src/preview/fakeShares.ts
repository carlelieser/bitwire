// Files and folders on another machine, as the fake engine treats them
// (#464, #511): a link to one is refused before it is probed, and
// `fs.freeSpace` gives no figure for one, which it never measures.

import type { FreeSpaceResult } from "../engine/rpc.gen";
import { refused } from "./refusals";
import type { SpacePlan } from "./scenarioTypes";

const VOLUME = "Macintosh HD";

/** A share's path, in either slash, as the engine tells one without opening it. */
const isShare = (path: string | undefined) => /^[\\/]{2}/u.test(path ?? "");

/** Refuses a link to a file on a share, as `job.probe` does. */
export function refuseShare(input: string): void {
  if (isShare(input)) {
    throw refused({ kind: "unsupported_locator", path: "input", rule: { name: "networkPath" } }, `${input} isn't on one of this computer's own drives`);
  }
}

export function fakeFreeSpace(plan: SpacePlan, directory: string | undefined): FreeSpaceResult {
  if (isShare(directory)) {
    return { freeBytes: null, reason: "networkPath" };
  }
  if (plan.kind === "unreadable") {
    throw refused({ kind: "storage", storage: "other" }, "free_space failed: the volume could not be read");
  }
  return { freeBytes: plan.freeBytes, volume: VOLUME };
}
