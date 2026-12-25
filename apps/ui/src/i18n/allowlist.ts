// An allowlist that may only shrink: each file it names may hold at most its
// count of what a check finds, a file it does not name holds none, and a count
// above what is found fails until it is lowered (A-150 addendum).

/** What a check found, as the lines it found it on, by file. */
export type Findings = Readonly<Record<string, readonly number[]>>;

export interface Allowlist {
  /** The allowlist's own file, as a person fixing it looks for it. */
  name: string;
  /** What the check counts, in the plural. */
  counted: string;
  /** The allowed count by file; a file not named has 0. */
  counts: Readonly<Record<string, number>>;
  /** What the author does about a file with more than its count, when it is not "lower the count". */
  fix?: string;
}

/** What is wrong, one sentence each. */
export function checkAllowlist(found: Findings, list: Allowlist): string[] {
  const files = [...new Set([...Object.keys(found), ...Object.keys(list.counts)])].sort();
  const problems = files.flatMap((file) => checkFile(file, found[file] ?? [], list));
  const keys = Object.keys(list.counts);
  const isSorted = keys.every((key, index) => index === 0 || (keys[index - 1] ?? "") < key);
  return isSorted ? problems : [`${list.name} is not sorted by file`, ...problems];
}

function checkFile(file: string, lines: readonly number[], list: Allowlist): string[] {
  const allowed = list.counts[file];
  const isCount = allowed === undefined || (Number.isInteger(allowed) && allowed > 0);
  if (!isCount) {
    return [`${file}: ${String(allowed)} in ${list.name} is not a count above 0; remove the entry`];
  }
  const limit = allowed ?? 0;
  if (lines.length > limit) {
    const fix = list.fix === undefined ? "" : `. ${list.fix}`;
    return [`${file}: ${lines.length} ${list.counted} (lines ${lines.join(", ")}), ${limit} allowed in ${list.name}${fix}`];
  }
  if (lines.length < limit) {
    const fix = lines.length === 0 ? "remove its entry" : `lower its count to ${lines.length}`;
    return [`${file}: ${limit} allowed in ${list.name} but ${lines.length} found; ${fix}`];
  }
  return [];
}
