import type { SettingsView } from "../engine/rpc.gen";
import { message } from "../i18n";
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
    above: { key: "connections.stall_after", problem: (limit) => message("settings-enter-more-than-stalled", { limit }) },
  },
  "connections.stall_after": {
    min: 1_000,
    max: 600_000,
    below: { key: "connections.read_timeout", problem: (limit) => message("settings-enter-less-than-silent", { limit }) },
  },
  "retry.max_after": { min: 1_000, max: 86_400_000 },
};

export function splitDuration(text: string, fallback: TimeUnit = "s"): { amount: string; unit: TimeUnit } {
  const match = /^\s*(\d*)\s*(ms|s|m|h)\s*$/.exec(text);
  return match === null ? { amount: text, unit: fallback } : { amount: match[1] ?? "", unit: match[2] as TimeUnit };
}

export function milliseconds(text: string | undefined): number | undefined {
  const match = /^\s*(\d+)\s*(ms|s|m|h)\s*$/.exec(text ?? "");
  return match === null ? undefined : Number(match[1]) * UNIT_MS[match[2] as TimeUnit];
}

export function inWords(ms: number): string {
  const unit = (["h", "m", "s", "ms"] as const).find((candidate) => ms % UNIT_MS[candidate] === 0) ?? "ms";
  const count = ms / UNIT_MS[unit];
  return message("settings-duration", { count, unit: NAMES[unit][count === 1 ? 0 : 1] });
}

export function unitsFor(key: DurationKey, current: TimeUnit): { value: TimeUnit; label: string }[] {
  const units = (["ms", "s", "m", "h"] as const).filter((unit) => unit === current || (unit !== "ms" && DURATIONS[key].max >= UNIT_MS[unit]));
  return units.map((unit) => ({ value: unit, label: LABELS[unit] }));
}

export function boundsIn(key: DurationKey, unit: TimeUnit): { min: number; max: number } {
  const rule = DURATIONS[key];
  return { min: Math.ceil(rule.min / UNIT_MS[unit]), max: Math.floor(rule.max / UNIT_MS[unit]) };
}

export function checkDuration(key: DurationKey, text: string, view: SettingsView | undefined): Checked<string> {
  const rule = DURATIONS[key];
  const ms = milliseconds(text);
  if (ms === undefined || ms < rule.min || ms > rule.max) {
    return { problem: message("settings-time-range", { min: inWords(rule.min), max: inWords(rule.max) }) };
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
