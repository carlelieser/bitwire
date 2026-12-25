import type { Section } from "../plugins/addFields";
import type { OptionRow } from "../plugins/wire";
import { linkWithoutLogin } from "../request/signIn";
import { displayName, type Entry } from "./model";
import type { Batch } from "./pluginRows";
import { probeOf } from "./pluginRows";

/** A link longer than this goes to no option source, as `resolve-request` would not carry it. */
const MAX_LINK_BYTES = 8 * 1024;

const ENCODER = new TextEncoder();

export const rowLabel = (section: Section, entry: Entry) => `${section.pluginName} options for ${displayName(entry)}`;

export const sharedLabel = (shared: { section: Section; rows: number }) => `${shared.section.pluginName} options for ${shared.rows === 1 ? "1 row" : `${shared.rows} rows`}`;

const ROWS_OF: Readonly<Record<Batch, string>> = { skip: "", replace: " that replace a download", add: " added again" };

export const SPLIT_NOTE = "These rows are more than one add takes, so they are added in several batches, and this step runs once for each, with these options.";

export function appliesTo(shared: { rows: number; batch: Batch; isLater: boolean }, isSplit: boolean): string {
  const count = shared.rows === 1 ? "1 row" : `${shared.rows.toLocaleString("en-US")} rows`;
  const applies = `Applies to ${count}${shared.isLater ? ROWS_OF[shared.batch] : ""}`;
  return isSplit ? `${applies}. ${SPLIT_NOTE}` : applies;
}

/** No more than its extension is given anyway. */
export function optionRow(section: Section, entry: Entry): OptionRow {
  const mime = probeOf(entry)?.mime;
  const typed = mime === undefined ? {} : { mime };
  if (section.kind === "steps") {
    return { name: displayName(entry), ...typed };
  }
  const link = linkWithoutLogin(entry.input);
  return ENCODER.encode(link).length > MAX_LINK_BYTES ? typed : { link, ...typed };
}
