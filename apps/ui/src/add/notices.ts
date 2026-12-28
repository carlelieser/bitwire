import { type Words, message, plain } from "../i18n";
import { displayName } from "./model";
import { notAppliedNotice } from "./notApplied";
import type { Added } from "./submit";

const SHOWN = 2;

export interface LeftOut {
  name: string;
  reason: string;
}

function listed(names: readonly string[]): string {
  const more = names.length > SHOWN ? ` ${message("add-more", { count: names.length - SHOWN })}` : "";
  return `${names.slice(0, SHOWN).join(", ")}${more}`;
}

/** How a reason is worded; a reason this window does not know says only that the rows were not added. */
function sentence(reason: string, names: readonly string[]): string {
  if (reason === "file_exists") {
    return message("add-not-added-file-exists", { names: listed(names) });
  }
  return names.length === 1 ? message("add-not-added-one", { names: listed(names) }) : message("add-not-added-many", { names: listed(names) });
}

export function notAddedNotice(rows: readonly LeftOut[]): Words | undefined {
  const reasons = [...new Set(rows.map((row) => row.reason))];
  const said = reasons.map((reason) => sentence(reason, rows.filter((row) => row.reason === reason).map((row) => row.name)));
  return said.length === 0 ? undefined : said.join(" ");
}

export function unreadNotice(added: Pick<Added, "ids" | "jobs">): string | undefined {
  if (added.jobs.length === added.ids.length) {
    return undefined;
  }
  return added.ids.length === 1 ? message("add-unread-one") : message("add-unread-many", { count: added.ids.length });
}

export function addNotice(added: Pick<Added, "ids" | "jobs" | "notApplied" | "notAdded">): string | undefined {
  const left = added.notAdded.map(({ entry, reason }) => ({ name: displayName(entry), reason }));
  const notices = [unreadNotice(added), notAddedNotice(left), notAppliedNotice(added.notApplied.map(displayName))];
  const said = notices.filter((notice) => notice !== undefined).map((notice) => (typeof notice === "string" ? notice : plain(notice)));
  return said.length === 0 ? undefined : said.join(" ");
}
