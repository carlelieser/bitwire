import type { SettingsView } from "../engine/rpc.gen";
import { message, type Words } from "../i18n";

export type Checked<Value> = { value: Value } | { problem: Words };

export function wholeNumber(text: string, min: number, max: number): Checked<number> {
  const trimmed = text.trim();
  const value = Number(trimmed);
  if (!/^\d+$/.test(trimmed) || value < min || value > max) {
    return { problem: message("settings-whole-number-range", { min, max }) };
  }
  return { value };
}

export function countShown(text: string, fallback: number, min: number, max: number): number {
  const trimmed = text.trim();
  return /^\d+$/.test(trimmed) ? Math.min(max, Math.max(min, Number(trimmed))) : fallback;
}

export function preallocateChoices(): { value: SettingsView["storage.preallocate"]; label: string }[] {
  return [
    { value: "auto", label: message("settings-preallocate-auto") },
    { value: "full", label: message("settings-preallocate-full") },
    { value: "none", label: message("settings-preallocate-none") },
  ];
}

type Policy = SettingsView["storage.conflict"];

export function conflictChoicesList(): { value: Policy; label: string }[] {
  return [
    { value: "rename", label: message("settings-conflict-rename") },
    { value: "overwrite", label: message("settings-conflict-overwrite") },
    { value: "skip", label: message("settings-conflict-skip") },
    { value: "fail", label: message("settings-conflict-fail") },
  ];
}

/** A policy stored by an engine of another version is kept first, so the list shows what the setting holds. */
export function conflictChoices(current: string): { value: Policy; label: string }[] {
  const choices = conflictChoicesList();
  const isKnown = choices.some((choice) => choice.value === current);
  return isKnown ? choices : [{ value: current as Policy, label: current }, ...choices];
}

export function remoteChangeChoices(): { value: SettingsView["resume.on_remote_change"]; label: string }[] {
  return [
    { value: "restart", label: message("settings-remote-change-restart") },
    { value: "fail", label: message("settings-remote-change-fail") },
    { value: "trust", label: message("settings-remote-change-trust") },
  ];
}

function idleExitsList(): { value: string; label: string }[] {
  return [
    { value: "5m", label: message("settings-idle-5m") },
    { value: "10m", label: message("settings-idle-10m") },
    { value: "30m", label: message("settings-idle-30m") },
    { value: "never", label: message("settings-idle-never") },
  ];
}

/** The offered idle times, with one set elsewhere, such as by a script, kept first. */
export function idleExits(current: string): { value: string; label: string }[] {
  const offered = idleExitsList();
  const isOffered = offered.some((choice) => choice.value === current);
  return isOffered ? offered : [{ value: current, label: current }, ...offered];
}

const SEGMENT_SIZES = ["256KiB", "512KiB", "1MiB", "4MiB", "16MiB"];

/** The offered sizes, with one set elsewhere, such as by a script, kept in its place. */
export function segmentSizes(current: string): { value: string; label: string }[] {
  const sizes = SEGMENT_SIZES.includes(current) ? SEGMENT_SIZES : [current, ...SEGMENT_SIZES];
  return sizes.map((size) => ({ value: size, label: size.replace(/(\d)([A-Z])/, "$1 $2") }));
}
