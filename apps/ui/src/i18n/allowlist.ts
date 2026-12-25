// An allowlist that may only shrink: a count above what is found fails until it is lowered.

export type Findings = Readonly<Record<string, readonly number[]>>;

export interface Allowlist {
  name: string;
  counted: string;
  /** A file not named has 0. */
  counts: Readonly<Record<string, number>>;
  fix?: string;
}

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
