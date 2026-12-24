// What the window says of the rows an add left out (FEATURES §5 "Add dialog").

import { displayName } from "./model";
import { notAppliedNotice } from "./notApplied";
import type { Added } from "./submit";

const SHOWN = 2;

/** A row left out, by name, and the reason the engine gave. */
export interface LeftOut {
  name: string;
  reason: string;
}

/** The names, two and then a count. */
function listed(names: readonly string[]): string {
  const more = names.length > SHOWN ? ` and ${names.length - SHOWN} more` : "";
  return `${names.slice(0, SHOWN).join(", ")}${more}`;
}

/** How a reason is worded; a reason this window does not know says only that the rows were not added. */
function sentence(reason: string, names: readonly string[]): string {
  if (reason === "file_exists") {
    return `Skipped ${listed(names)}: a file has this name.`;
  }
  return `${listed(names)} ${names.length === 1 ? "was" : "were"} not added.`;
}

/** The toast for the rows the engine left out, one sentence for each reason; nothing when there are none. */
export function notAddedNotice(rows: readonly LeftOut[]): string | undefined {
  const reasons = [...new Set(rows.map((row) => row.reason))];
  const said = reasons.map((reason) => sentence(reason, rows.filter((row) => row.reason === reason).map((row) => row.name)));
  return said.length === 0 ? undefined : said.join(" ");
}

/** The count of an add whose views could not all be read back, so its jobs can't be named. */
export function unreadNotice(added: Pick<Added, "ids" | "jobs">): string | undefined {
  if (added.jobs.length === added.ids.length) {
    return undefined;
  }
  return added.ids.length === 1 ? "Added 1 download." : `Added ${added.ids.length.toLocaleString("en-US")} downloads.`;
}

/** Everything an add has to say of its rows, as one text; nothing when it added them all and read them back. */
export function addNotice(added: Pick<Added, "ids" | "jobs" | "notApplied" | "notAdded">): string | undefined {
  const left = added.notAdded.map(({ entry, reason }) => ({ name: displayName(entry), reason }));
  const notices = [unreadNotice(added), notAddedNotice(left), notAppliedNotice(added.notApplied.map(displayName))];
  const said = notices.filter((notice) => notice !== undefined);
  return said.length === 0 ? undefined : said.join(" ");
}
