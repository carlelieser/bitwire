// How long finished downloads stay in the history (FEATURES §5 "Settings",
// Downloads): the engine's value as a unit and a number, and the window's
// words for a value the engine refuses, from the refusal's field and rule,
// never from its message.

import { engineData } from "../engine/errors";
import type { CountRange, RetentionRule } from "../engine/rpc.gen";

export type KeepUnit = "forever" | "days" | "items";

export interface Kept {
  unit: KeepUnit;
  /** The number as text, empty for Forever. */
  count: string;
}

export const RETENTION_KEY = "history.retention";

export const KEEP_CHOICES: { value: KeepUnit; label: string }[] = [
  { value: "forever", label: "Forever" },
  { value: "days", label: "Days…" },
  { value: "items", label: "Items…" },
];

/** What the field takes, from FEATURES F-3.4; the engine holds the same bounds and has the last word. */
export const KEEP_BOUNDS: Record<Exclude<KeepUnit, "forever">, { min: number; max: number; label: string }> = {
  days: { min: 1, max: 36_500, label: "Days to keep" },
  items: { min: 1, max: 1_000_000, label: "Downloads to keep" },
};

/** The unit and number of a value as the engine reads it back: `forever`, `30d`, `500 items`, `1 item`. */
export function keptOf(value: string): Kept {
  const days = /^(\d+)d$/.exec(value)?.[1];
  const items = /^(\d+) items?$/.exec(value)?.[1];
  if (days !== undefined) {
    return { unit: "days", count: days };
  }
  return items === undefined ? { unit: "forever", count: "" } : { unit: "items", count: items };
}

/** The value to send for a unit and the number typed beside it. */
export function keptValue(unit: KeepUnit, count: string): string {
  const text = count.trim();
  if (unit === "forever") {
    return "forever";
  }
  if (unit === "days") {
    return `${text}d`;
  }
  return `${text} ${text === "1" ? "item" : "items"}`;
}

/** The value as a person reads it: "30 days", "1 day", "500 downloads", "1 download". */
export function keptLabel(value: string): string {
  const { unit, count } = keptOf(value);
  const noun = unit === "days" ? "day" : "download";
  return unit === "forever" ? "forever" : `${count} ${noun}${count === "1" ? "" : "s"}`;
}

function rangeProblem(range: CountRange): string {
  const noun = range.unit === "days" ? "days" : "downloads";
  return `Enter a number of ${noun} from ${range.min.toLocaleString("en-US")} to ${range.max.toLocaleString("en-US")}.`;
}

function ruleProblem(rule: RetentionRule): string {
  switch (rule.name) {
    case "notARetention":
      return "Enter a number of days or downloads, or choose Forever.";
    case "notACount":
      return "Enter a whole number.";
    case "tooLarge":
    case "tooSmall":
      return rangeProblem(rule.range);
  }
}

function isRetentionRule(rule: { name: string }): rule is RetentionRule {
  return ["notARetention", "notACount", "tooLarge", "tooSmall"].includes(rule.name);
}

/** The window's words for a refused value; `undefined` when `error` is no refusal of `history.retention` it knows, so the caller shows the engine's message. */
export function retentionRefusal(error: unknown): string | undefined {
  const data = engineData(error);
  if (data?.kind !== "invalid_input" || data.field !== RETENTION_KEY || data.rule === undefined || !isRetentionRule(data.rule)) {
    return undefined;
  }
  return ruleProblem(data.rule);
}
