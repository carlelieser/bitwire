// A skipped duplicate's options are not applied: the job it matches keeps its own.

const SHOWN = 2;

export function notAppliedNotice(names: readonly string[]): string | undefined {
  if (names.length === 0) {
    return undefined;
  }
  const listed = names.slice(0, SHOWN).join(", ");
  const more = names.length > SHOWN ? ` and ${names.length - SHOWN} more` : "";
  return `Options not applied to ${listed}${more}: already in downloads.`;
}
