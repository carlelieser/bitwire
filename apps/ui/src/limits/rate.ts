// Speed limits as people write and read them (FEATURES F-2.4, §5 "Command
// palette"). The units and the labels' examples are in `rateLabels.json`, which
// the tray's menu reads too, so both write a rate the same way.

import labels from "./rateLabels.json";

const UNLIMITED = "Unlimited";
const WORDS_FOR_NONE: readonly string[] = ["off", "unlimited", "none"];

/** Bytes per second of each unit a person or the engine writes; decimal unless it ends in `ib`. */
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

/** A number, an optional unit, and an optional `/s`: `5`, `500k`, `1.5 MB/s`, `1MiB`. */
const RATE = /^(\d+(?:\.\d+)?)\s*([a-z]+)?(?:\s*\/\s*s)?$/;

/** A bare number is megabytes, as in `limit 5`. */
const DEFAULT_UNIT = "m";

/**
 * Bytes per second for the text; `null` for no limit (`off`, `unlimited`);
 * `undefined` when the text is not a rate. A rate outside what the engine
 * accepts is still a rate: the engine refuses it.
 */
export function parseRate(text: string): number | null | undefined {
  const lowered = text.trim().toLowerCase();
  if (WORDS_FOR_NONE.includes(lowered)) {
    return null;
  }
  const match = RATE.exec(lowered);
  const multiplier = MULTIPLIERS[match?.[2] ?? DEFAULT_UNIT];
  if (match === null || multiplier === undefined) {
    return undefined;
  }
  const bytes = Math.round(Number(match[1]) * multiplier);
  return bytes >= 1 && Number.isSafeInteger(bytes) ? bytes : undefined;
}

/** "5 MB/s", at most two decimals; `Unlimited` for no limit. Always decimal, as the engine's limits are. */
export function formatRate(bytesPerSecond: number | null): string {
  if (bytesPerSecond === null) {
    return UNLIMITED;
  }
  const unit = labels.units.find(({ bytes }) => bytesPerSecond >= bytes) ?? labels.units[labels.units.length - 1];
  if (unit === undefined) {
    throw new Error("rateLabels.json has no units");
  }
  const hundredths = Math.floor((bytesPerSecond * 100 + unit.bytes / 2) / unit.bytes);
  const whole = Math.floor(hundredths / 100);
  const fraction = String(hundredths % 100).padStart(2, "0").replace(/0$/, "");
  return `${fraction === "0" ? whole : `${whole}.${fraction}`} ${unit.name}/s`;
}
