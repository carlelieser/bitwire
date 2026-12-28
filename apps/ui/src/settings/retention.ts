// Refusals are worded from the refusal's field and rule, never its message.

import { engineData } from "../engine/errors";
import { message } from "../i18n";
import type { CountRange, RetentionRule } from "../engine/rpc.gen";

export type KeepUnit = "forever" | "days" | "items";

export interface Kept {
  unit: KeepUnit;
  count: string;
}

export const RETENTION_KEY = "history.retention";

export const KEEP_CHOICES: { value: KeepUnit; label: string }[] = [
  { value: "forever", label: message("settings-retention-forever") },
  { value: "days", label: message("settings-retention-days") },
  { value: "items", label: message("settings-retention-items") },
];

/** The engine holds the same bounds and has the last word. */
export const KEEP_BOUNDS: Record<Exclude<KeepUnit, "forever">, { min: number; max: number; label: string }> = {
  days: { min: 1, max: 36_500, label: message("settings-retention-days-label") },
  items: { min: 1, max: 1_000_000, label: message("settings-retention-items-label") },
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
  return text === "1" ? message("settings-retention-one-item") : message("settings-retention-many-items", { text });
}

function rangeProblem(range: CountRange): string {
  return range.unit === "days" ? message("settings-range-days", { min: range.min.toLocaleString(), max: range.max.toLocaleString() }) : message("settings-range-downloads", { min: range.min.toLocaleString(), max: range.max.toLocaleString() });
}

function ruleProblem(rule: RetentionRule): string {
  switch (rule.name) {
    case "notARetention":
      return message("settings-retention-enter-number");
    case "notACount":
      return message("settings-enter-whole-number");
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
