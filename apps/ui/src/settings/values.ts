// What a settings field accepts before it is sent, and how values read.

import type { SettingsView } from "../engine/rpc.gen";
import type { Words } from "../i18n";

/** A number to send, or why the text is not one. */
export type Checked<Value> = { value: Value } | { problem: Words };

export function wholeNumber(text: string, min: number, max: number): Checked<number> {
  const trimmed = text.trim();
  const value = Number(trimmed);
  if (!/^\d+$/.test(trimmed) || value < min || value > max) {
    return { problem: `Enter a whole number from ${min} to ${max}.` };
  }
  return { value };
}

/** The number a stepper counts from: the one the field shows when it is a whole number, held within the bounds, else the one in effect. */
export function countShown(text: string, fallback: number, min: number, max: number): number {
  const trimmed = text.trim();
  return /^\d+$/.test(trimmed) ? Math.min(max, Math.max(min, Number(trimmed))) : fallback;
}

export const PREALLOCATE: { value: SettingsView["storage.preallocate"]; label: string }[] = [
  { value: "auto", label: "Automatic" },
  { value: "full", label: "Always" },
  { value: "none", label: "Never" },
];

type Policy = SettingsView["storage.conflict"];

export const CONFLICT: { value: Policy; label: string }[] = [
  { value: "rename", label: "Rename" },
  { value: "overwrite", label: "Overwrite" },
  { value: "skip", label: "Skip" },
  { value: "fail", label: "Fail" },
];

/** The policies, with one an engine of another version stored kept first, so the list shows what the setting holds. */
export function conflictChoices(current: string): typeof CONFLICT {
  const isKnown = CONFLICT.some((choice) => choice.value === current);
  return isKnown ? CONFLICT : [{ value: current as Policy, label: current }, ...CONFLICT];
}

export const REMOTE_CHANGE: { value: SettingsView["resume.on_remote_change"]; label: string }[] = [
  { value: "restart", label: "Restart" },
  { value: "fail", label: "Fail" },
  { value: "trust", label: "Keep going" },
];

const IDLE_EXITS = [
  { value: "5m", label: "5 min" },
  { value: "10m", label: "10 min" },
  { value: "30m", label: "30 min" },
  { value: "never", label: "Never" },
];

/** The offered idle times, with one set elsewhere, such as by a script, kept first. */
export function idleExits(current: string): { value: string; label: string }[] {
  const isOffered = IDLE_EXITS.some((choice) => choice.value === current);
  return isOffered ? IDLE_EXITS : [{ value: current, label: current }, ...IDLE_EXITS];
}

const SEGMENT_SIZES = ["256KiB", "512KiB", "1MiB", "4MiB", "16MiB"];

/** The offered sizes, with one set elsewhere, such as by a script, kept in its place. */
export function segmentSizes(current: string): { value: string; label: string }[] {
  const sizes = SEGMENT_SIZES.includes(current) ? SEGMENT_SIZES : [current, ...SEGMENT_SIZES];
  return sizes.map((size) => ({ value: size, label: size.replace(/(\d)([A-Z])/, "$1 $2") }));
}
