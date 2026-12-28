// A skipped duplicate's options are not applied: the job it matches keeps its own.

import { message } from "../i18n";

const SHOWN = 2;

export function notAppliedNotice(names: readonly string[]): string | undefined {
  if (names.length === 0) {
    return undefined;
  }
  const listed = names.slice(0, SHOWN).join(", ");
  const more = names.length > SHOWN ? ` ${message("add-more", { count: names.length - SHOWN })}` : "";
  return message("add-options-not-applied", { listed: `${listed}${more}` });
}
