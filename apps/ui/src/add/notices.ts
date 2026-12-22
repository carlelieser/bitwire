// What the window says of the rows an add left out (FEATURES §5 "Add dialog").

import type { Entry } from "./model";
import { displayName } from "./model";
import { notAppliedNotice } from "./notApplied";
import type { Added } from "./submit";

const SHOWN = 2;

/** The toast for the rows `skip` left out because a file has their name; nothing when there are none. */
export function notAddedNotice(names: readonly string[]): string | undefined {
  if (names.length === 0) {
    return undefined;
  }
  const listed = names.slice(0, SHOWN).join(", ");
  const more = names.length > SHOWN ? ` and ${names.length - SHOWN} more` : "";
  return `Skipped ${listed}${more}: a file has this name.`;
}

const namesOf = (entries: readonly Entry[]) => entries.map(displayName);

/** Everything an add has to say of its rows, as one text; nothing when it added them all. */
export function addNotice(added: Pick<Added, "notApplied" | "notAdded">): string | undefined {
  const notices = [notAddedNotice(namesOf(added.notAdded)), notAppliedNotice(namesOf(added.notApplied))];
  const said = notices.filter((notice) => notice !== undefined);
  return said.length === 0 ? undefined : said.join(" ");
}
