// What the fake server says about a link, chosen by words in it.

import type { ProbeResult } from "../engine/rpc.gen";
import { refused } from "./refusals";

const MB = 1_000_000;
const GB = 1_000 * MB;

/** The first word found in the link decides; any other link is 700 MB. */
const BY_WORD: readonly (readonly [string, number | undefined])[] = [
  ["huge", 40 * GB],
  ["big", 4.7 * GB],
  ["small", 3 * MB],
  ["unknown-size", undefined],
];

const DEFAULT_SIZE = 700 * MB;

export function probeOf(input: string): ProbeResult {
  if (input.includes("broken")) {
    const host = URL.parse(input)?.host ?? input;
    throw refused({ kind: "invalid_input", error: { kind: "no_source" } }, `no_source (ChangeSource): ${host} answered 404 Not Found`);
  }
  const found = BY_WORD.find(([word]) => input.includes(word));
  const size = found === undefined ? DEFAULT_SIZE : found[1];
  const suggestedName = URL.parse(input)?.pathname.split("/").filter((part) => part.length > 0).pop();
  return { hasRanges: true, mime: "application/octet-stream", ...(size === undefined ? {} : { size }), ...(suggestedName === undefined ? {} : { suggestedName }) };
}
