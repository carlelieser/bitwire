// Settings that are lengths of time: what each accepts, as the engine checks
// it, and how a value splits into a number and a unit for its field.

import type { SettingsView } from "../engine/rpc.gen";
import type { Checked } from "./values";

export type DurationKey = "connections.read_timeout" | "connections.stall_after" | "retry.max_after";

export type TimeUnit = "ms" | "s" | "m" | "h";

const UNIT_MS: Record<TimeUnit, number> = { h: 3_600_000, m: 60_000, s: 1_000, ms: 1 };

const NAMES: Record<TimeUnit, [string, string]> = { h: ["hour", "hours"], m: ["minute", "minutes"], s: ["second", "seconds"], ms: ["millisecond", "milliseconds"] };

const LABELS: Record<TimeUnit, string> = { h: "hr", m: "min", s: "sec", ms: "ms" };

interface DurationRule {
  min: number;
  max: number;
  /** Another setting this one must stay below, and what to say when it does not. */
  below?: { key: DurationKey; problem: (limit: string) => string };
  /** Another setting this one must stay above. */
  above?: { key: DurationKey; problem: (limit: string) => string };
}

/** The ranges and order the engine enforces (ARCHITECTURE §12.4), in milliseconds. */
export const DURATIONS: Record<DurationKey, DurationRule> = {
  "connections.read_timeout": {
    min: 5_000,
    max: 600_000,
    above: { key: "connections.stall_after", problem: (limit) => `Enter more than ${limit}, the time after which a connection shows as stalled.` },
  },
  "connections.stall_after": {
    min: 1_000,
    max: 600_000,
    below: { key: "connections.read_timeout", problem: (limit) => `Enter less than ${limit}, the time after which a silent server is given up on.` },
  },
  "retry.max_after": { min: 1_000, max: 86_400_000 },
};

/** "30s" as a number and a unit; text that is not a duration keeps its digits and the given unit. */
export function splitDuration(text: string, fallback: TimeUnit = "s"): { amount: string; unit: TimeUnit } {
  const match = /^\s*(\d*)\s*(ms|s|m|h)\s*$/.exec(text);
  return match === null ? { amount: text, unit: fallback } : { amount: match[1] ?? "", unit: match[2] as TimeUnit };
}

/** Milliseconds in a duration the engine wrote, or `undefined` for other text. */
export function milliseconds(text: string | undefined): number | undefined {
  const match = /^\s*(\d+)\s*(ms|s|m|h)\s*$/.exec(text ?? "");
  return match === null ? undefined : Number(match[1]) * UNIT_MS[match[2] as TimeUnit];
}

/** "10 minutes", in the largest unit that holds it exactly. */
export function inWords(ms: number): string {
  const unit = (["h", "m", "s", "ms"] as const).find((candidate) => ms % UNIT_MS[candidate] === 0) ?? "ms";
  const count = ms / UNIT_MS[unit];
  return `${count} ${NAMES[unit][count === 1 ? 0 : 1]}`;
}

/** The units a field offers: those its range reaches a whole one of, and the unit in effect. */
export function unitsFor(key: DurationKey, current: TimeUnit): { value: TimeUnit; label: string }[] {
  const units = (["ms", "s", "m", "h"] as const).filter((unit) => unit === current || (unit !== "ms" && DURATIONS[key].max >= UNIT_MS[unit]));
  return units.map((unit) => ({ value: unit, label: LABELS[unit] }));
}

/** The smallest and largest whole count of `unit` in the range of `key`. */
export function boundsIn(key: DurationKey, unit: TimeUnit): { min: number; max: number } {
  const rule = DURATIONS[key];
  return { min: Math.ceil(rule.min / UNIT_MS[unit]), max: Math.floor(rule.max / UNIT_MS[unit]) };
}

/** The value to send for `text`, or why the engine would refuse it given the other settings in `view`. */
export function checkDuration(key: DurationKey, text: string, view: SettingsView | undefined): Checked<string> {
  const rule = DURATIONS[key];
  const ms = milliseconds(text);
  if (ms === undefined || ms < rule.min || ms > rule.max) {
    return { problem: `Enter a time from ${inWords(rule.min)} to ${inWords(rule.max)}.` };
  }
  const below = rule.below === undefined ? undefined : milliseconds(view?.[rule.below.key]);
  if (rule.below !== undefined && below !== undefined && ms >= below) {
    return { problem: rule.below.problem(inWords(below)) };
  }
  const above = rule.above === undefined ? undefined : milliseconds(view?.[rule.above.key]);
  if (rule.above !== undefined && above !== undefined && ms <= above) {
    return { problem: rule.above.problem(inWords(above)) };
  }
  const { amount, unit } = splitDuration(text);
  return { value: `${Number(amount)}${unit}` };
}
