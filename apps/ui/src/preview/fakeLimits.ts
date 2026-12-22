// The fake engine's speed limit settings, kept as the real one keeps them
// (ARCHITECTURE §12.4): text such as `"5MB"` from 1KB to 100GB per second,
// written back in the largest unit that holds it exactly, and presets at
// most 8, slowest first, each once.

import { refused, settingRefused } from "./refusals";

const RANGE = { min: 1_000, max: 100_000_000_000 };
const MAX_PRESETS = 8;

/** The engine's size units, largest first; case matters. */
const UNITS: readonly (readonly [string, number])[] = [
  ["GiB", 1_073_741_824],
  ["MiB", 1_048_576],
  ["KiB", 1_024],
  ["GB", 1_000_000_000],
  ["MB", 1_000_000],
  ["KB", 1_000],
  ["B", 1],
];

const NOT_A_LIMIT = 'is not a limit per second such as "5MB" or "500KB"';

/** A limit as the engine writes it. */
export function engineRate(bytesPerSecond: number): string {
  const unit = UNITS.find(([, size]) => bytesPerSecond % size === 0) ?? UNITS[UNITS.length - 1];
  return unit === undefined ? `${bytesPerSecond}B` : `${bytesPerSecond / unit[1]}${unit[0]}`;
}

function bytesOf(key: string, text: unknown): number {
  const match = typeof text === "string" ? /^\s*(\d+)\s*([A-Za-z]*)\s*$/.exec(text) : null;
  const size = UNITS.find(([name]) => name === (match?.[2] === "" ? "B" : match?.[2]));
  if (match === null || size === undefined) {
    throw settingRefused(key, NOT_A_LIMIT);
  }
  const bytes = Number(match[1]) * size[1];
  if (bytes < RANGE.min || bytes > RANGE.max) {
    throw settingRefused(key, "must be from 1KB to 100GB per second");
  }
  return bytes;
}

/** The text kept for `limits.download`; `undefined` for `null` and `"unlimited"`, which mean none. */
export function canonicalLimit(value: string | null): string | undefined {
  return value === null || value === "unlimited" ? undefined : engineRate(bytesOf("limits.download", value));
}

/** The presets as kept: refused past 8 or when one is not a limit, then sorted by speed with repeats dropped. */
export function canonicalPresets(values: readonly string[]): string[] {
  if (values.length > MAX_PRESETS) {
    throw settingRefused("limits.presets", `must have at most ${MAX_PRESETS} limits`);
  }
  const bytes = values.map((value) => bytesOf("limits.presets", value));
  return [...new Set(bytes)].sort((first, second) => first - second).map(engineRate);
}

/** Refuses a queue's limit, as `queue.create` and `queue.update` do, when it is outside the range; `null` and absent pass. */
export function checkQueueLimit(limit: number | null | undefined): void {
  if (typeof limit === "number" && (limit < RANGE.min || limit > RANGE.max)) {
    throw refused({ kind: "invalid_input" }, `a speed limit of ${limit} bytes per second is outside 1KB to 100GB per second`);
  }
}
