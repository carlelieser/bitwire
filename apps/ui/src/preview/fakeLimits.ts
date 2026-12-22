// The fake engine's speed limits: the range and preset rules the engine
// checks, and its refusals, which carry the field and the rule broken.

import type { EngineError } from "../engine/errors";
import type { LimitField, LimitRule } from "../engine/rpc.gen";
import { refused } from "./refusals";

const MIN_RATE = 1_000;
const MAX_RATE = 100_000_000_000;
const MAX_PRESETS = 8;

const UNITS: Readonly<Record<string, number>> = {
  B: 1,
  KB: 1_000,
  MB: 1_000_000,
  GB: 1_000_000_000,
  KiB: 1_024,
  MiB: 1_048_576,
  GiB: 1_073_741_824,
};

/** The engine's wording for each rule. */
function reason(rule: LimitRule): string {
  switch (rule.name) {
    case "outOfRange":
      return "a speed limit must be from 1KB to 100GB per second";
    case "tooManyPresets":
      return `there can be at most ${rule.max} speed limit presets`;
    case "notARate":
      return "a speed limit is a size per second such as 5MB or 500KB";
  }
}

export function limitRefused(field: LimitField, rule: LimitRule): EngineError {
  return refused({ kind: "invalid_input", field, rule }, reason(rule));
}

/** `bytesPerSecond`, refused outside 1 KB/s to 100 GB/s. */
export function checkedRate(bytesPerSecond: number, field: LimitField): number {
  if (bytesPerSecond < MIN_RATE || bytesPerSecond > MAX_RATE) {
    throw limitRefused(field, { name: "outOfRange", min: MIN_RATE, max: MAX_RATE });
  }
  return bytesPerSecond;
}

/** A limit written like `"5MB"`, in bytes per second. */
export function parsedRate(text: string, field: LimitField): number {
  const match = /^(\d+)([KMG]i?B|B)?$/.exec(text.trim());
  const unit = UNITS[match?.[2] ?? "B"];
  if (match === null || unit === undefined) {
    throw limitRefused(field, { name: "notARate" });
  }
  return checkedRate(Number(match[1]) * unit, field);
}

/** Presets as the engine keeps them: at most eight, slowest first, each once. */
export function checkedPresets(presets: readonly string[]): string[] {
  if (presets.length > MAX_PRESETS) {
    throw limitRefused("limits.presets", { name: "tooManyPresets", max: MAX_PRESETS });
  }
  const rates = presets.map((text) => parsedRate(text, "limits.presets"));
  const sorted = [...rates].sort((slower, faster) => slower - faster);
  const kept = sorted.filter((rate, index) => index === 0 || sorted[index - 1] !== rate);
  return kept.map(rateText);
}

/** A limit as the engine writes it, in the largest unit, binary or decimal, that holds it exactly. */
export function rateText(bytesPerSecond: number): string {
  const largestFirst = Object.entries(UNITS).sort(([, smaller], [, larger]) => larger - smaller);
  const [name, size] = largestFirst.find(([, unit]) => bytesPerSecond % unit === 0) ?? ["B", 1];
  return `${bytesPerSecond / size}${name}`;
}
