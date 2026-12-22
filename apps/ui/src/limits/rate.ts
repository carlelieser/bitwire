// Speed limits as people type and read them (FEATURES F-2.4, §5 "Command
// palette"): `5`, `500k`, `1.5 MB/s`, `off`. Units are decimal, as the
// engine's `5MB` is, so 1 KB/s is 1,000 bytes per second.

const UNLIMITED_WORDS: ReadonlySet<string> = new Set(["off", "unlimited", "none"]);

/** Bytes per second in one of each unit; `k`, `m`, and `g` are the decimal ones. */
const MULTIPLIERS: Readonly<Record<string, number>> = {
  b: 1,
  k: 1_000,
  kb: 1_000,
  kib: 1_024,
  m: 1_000_000,
  mb: 1_000_000,
  mib: 1_048_576,
  g: 1_000_000_000,
  gb: 1_000_000_000,
  gib: 1_073_741_824,
};

/** A number with a unit alone when it has one, then the optional `/s` or `ps`. */
const RATE = /^(\d+(?:\.\d+)?|\.\d+)\s*([a-z]*?)\s*(?:\/s|ps)?$/;

/** A bare number is in MB/s, as in the palette's `limit 5`. */
const BARE_UNIT = "m";

/**
 * Bytes per second for text such as `5`, `500k`, or `1.5 MB/s`; `null` for
 * `off` or `unlimited`; `undefined` when the text is not a rate. The number
 * is not range-checked: the caller holds the limits.
 */
export function parseRate(text: string): number | null | undefined {
  const typed = text.trim().toLowerCase();
  if (UNLIMITED_WORDS.has(typed)) {
    return null;
  }
  const match = RATE.exec(typed);
  const unit = match?.[2] === "" ? BARE_UNIT : match?.[2];
  const multiplier = unit === undefined ? undefined : MULTIPLIERS[unit];
  if (match === null || multiplier === undefined) {
    return undefined;
  }
  return Math.round(Number(match[1]) * multiplier);
}

/** A number alone, which takes the unit beside it; anything else carries its own, as `500k` does. */
const AMOUNT = /^(\d+(\.\d+)?|\.\d+)$/;

/** `parseRate` of what a number field and its unit select hold: a number alone takes the select's unit, one typed with a unit of its own keeps it. */
export function parseTypedRate(amount: string, unit: "KB" | "MB"): number | null | undefined {
  const typed = amount.trim();
  return parseRate(AMOUNT.test(typed) ? `${typed}${unit}` : typed);
}

/** Whether the text is a number alone, with no unit of its own. */
export function isBareAmount(text: string): boolean {
  return AMOUNT.test(text.trim());
}

const UNITS: readonly (readonly [string, number])[] = [
  ["GB/s", 1_000_000_000],
  ["MB/s", 1_000_000],
  ["KB/s", 1_000],
];

/** One decimal, with none shown for a whole number: "5", "1.5". */
function oneDecimal(value: number): string {
  return String(Math.round(value * 10) / 10);
}

/** "5 MB/s" or "1.5 MB/s" in the largest unit that holds it; `null` is "Unlimited". */
export function formatRate(bytesPerSecond: number | null): string {
  if (bytesPerSecond === null) {
    return "Unlimited";
  }
  const index = UNITS.findIndex(([, size]) => bytesPerSecond >= size);
  const unit = UNITS[index];
  if (unit === undefined) {
    return `${bytesPerSecond} B/s`;
  }
  const shown = oneDecimal(bytesPerSecond / unit[1]);
  const larger = UNITS[index - 1];
  // 999.96 KB/s rounds to 1000, which reads as 1 MB/s.
  return shown === "1000" && larger !== undefined ? `1 ${larger[0]}` : `${shown} ${unit[0]}`;
}
