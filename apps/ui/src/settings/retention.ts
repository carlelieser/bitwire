// Refusals are worded from the refusal's field and rule, never its message.

import { engineData } from "../engine/errors";
import type { CountRange, RetentionRule } from "../engine/rpc.gen";

export type KeepUnit = "forever" | "days" | "items";

export interface Kept {
  unit: KeepUnit;
  count: string;
}

export const RETENTION_KEY = "history.retention";

export const KEEP_CHOICES: { value: KeepUnit; label: string }[] = [
  { value: "forever", label: "Forever" },
  { value: "days", label: "Days…" },
  { value: "items", label: "Items…" },
];

/** The engine holds the same bounds and has the last word. */
export const KEEP_BOUNDS: Record<Exclude<KeepUnit, "forever">, { min: number; max: number; label: string }> = {
  days: { min: 1, max: 36_500, label: "Days to keep" },
  items: { min: 1, max: 1_000_000, label: "Downloads to keep" },
};

export function keptOf(value: string): Kept {
  const days = /^(\d+)d$/.exec(value)?.[1];
  const items = /^(\d+) items?$/.exec(value)?.[1];
  if (days !== undefined) {
    return { unit: "days", count: days };
  }
  return items === undefined ? { unit: "forever", count: "" } : { unit: "items", count: items };
}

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

function rangeProblem(range: CountRange): string {
  const noun = range.unit === "days" ? "days" : "downloads";
  return `Enter a number of ${noun} from ${range.min.toLocaleString()} to ${range.max.toLocaleString()}.`;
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

export function retentionRefusal(error: unknown): string | undefined {
  const data = engineData(error);
  if (data?.kind !== "invalid_input" || data.field !== RETENTION_KEY || data.rule === undefined || !isRetentionRule(data.rule)) {
    return undefined;
  }
  return ruleProblem(data.rule);
}
