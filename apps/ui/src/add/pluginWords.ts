import type { Section } from "../plugins/addFields";
import type { OptionRow } from "../plugins/wire";
import { message } from "../i18n";
import { linkWithoutLogin } from "../request/signIn";
import { displayName, type Entry } from "./model";
import type { Batch } from "./pluginRows";
import { probeOf } from "./pluginRows";

/** A link longer than this goes to no option source, as `resolve-request` would not carry it. */
const MAX_LINK_BYTES = 8 * 1024;

const ENCODER = new TextEncoder();

export const rowLabel = (section: Section, entry: Entry) => message("add-plugin-options-for", { plugin: section.pluginName, name: displayName(entry) });

export const sharedLabel = (shared: { section: Section; rows: number }) => message("add-plugin-options-for-shared", { plugin: shared.section.pluginName, count: shared.rows });

export function splitNote(): string {
  return message("add-split-note");
}

export function appliesTo(shared: { rows: number; batch: Batch; isLater: boolean }, isSplit: boolean): string {
  const id = !shared.isLater || shared.batch === "skip" ? "add-applies-to" : shared.batch === "replace" ? "add-applies-to-replace" : "add-applies-to-add";
  const applies = message(id, { count: shared.rows });
  return isSplit ? `${applies}. ${splitNote()}` : applies;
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
