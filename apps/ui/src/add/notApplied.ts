// What the window says when an add skipped a duplicate whose row carried
// options (FEATURES §5 "Add dialog"): the job it matches keeps its own.

const SHOWN = 2;

/** The toast for the rows `job.add` reported in `requestOptionsNotApplied`; nothing when there are none. */
export function notAppliedNotice(names: readonly string[]): string | undefined {
  if (names.length === 0) {
    return undefined;
  }
  const listed = names.slice(0, SHOWN).join(", ");
  const more = names.length > SHOWN ? ` and ${names.length - SHOWN} more` : "";
  return `Options not applied to ${listed}${more}: already in downloads.`;
}
