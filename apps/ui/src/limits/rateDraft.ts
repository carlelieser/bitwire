// The speed limit field shared by the queue sheet and Settings → Limits
// (FEATURES §5): a switch, a number, and KB/s or MB/s, and what each
// combination stands for in bytes per second.

import type { ErrorField } from "../engine/rpc.gen";
import { isBareAmount, parseRate, parseTypedRate } from "./rate";
import { limitProblem } from "./refusal";

/** The range the engine accepts, in bytes per second (F-2.4). */
export const RATE_RANGE = { min: 1_000, max: 100_000_000_000 } as const;

export type RateUnit = "KB" | "MB";

export const RATE_UNITS: readonly { value: RateUnit; label: string }[] = [
  { value: "KB", label: "KB/s" },
  { value: "MB", label: "MB/s" },
];

export interface RateDraft {
  isOn: boolean;
  /** What the number field holds, which may not be a number yet. */
  amount: string;
  unit: RateUnit;
}

/** Turning the switch on starts here: 1 MB/s, the first of the default presets. */
const FIRST_AMOUNT = "1";


/** The field for a limit in bytes per second, `null` or absent for none: MB/s from 1 MB/s up when it is whole KB/s, else KB/s. */
export function rateDraftOf(bytesPerSecond: number | null | undefined): RateDraft {
  if (bytesPerSecond === null || bytesPerSecond === undefined) {
    return { isOn: false, amount: "", unit: "MB" };
  }
  const isMegabytes = bytesPerSecond >= 1_000_000 && bytesPerSecond % 1_000 === 0;
  return isMegabytes ? { isOn: true, amount: String(bytesPerSecond / 1_000_000), unit: "MB" } : { isOn: true, amount: String(bytesPerSecond / 1_000), unit: "KB" };
}

export function isSameRate(first: RateDraft, second: RateDraft): boolean {
  return first.isOn === second.isOn && first.amount === second.amount && first.unit === second.unit;
}

/** The switch turned on or off; a field with no number yet gets the first one. */
export function withSwitch(draft: RateDraft, isOn: boolean): RateDraft {
  const amount = draft.amount.trim() === "" ? FIRST_AMOUNT : draft.amount;
  return isOn ? { ...draft, isOn, amount } : { ...draft, isOn };
}

/** Bytes per second the field stands for, `null` for none; or why the number is not one. */
export function checkRate(draft: RateDraft): { value: number | null } | { problem: string } {
  if (!draft.isOn) {
    return { value: null };
  }
  const bytes = parseTypedRate(draft.amount, draft.unit);
  const problem = rateProblem(bytes, "downloadLimit");
  return problem === undefined && typeof bytes === "number" ? { value: bytes } : { problem: problem ?? "" };
}

/** A number typed with a unit of its own (`500k`, `5 MB/s`) as the number and unit the field shows, so the two agree; the draft as it is when it has none or is not a limit. */
export function settled(draft: RateDraft): RateDraft {
  const checked = checkRate(draft);
  if (!("value" in checked) || checked.value === null || isBareAmount(draft.amount)) {
    return draft;
  }
  return rateDraftOf(checked.value);
}

/** The unit chosen in the select: a unit typed with the number gives way to it, and the number stays. */
export function withUnit(draft: RateDraft, unit: RateUnit): RateDraft {
  const number = NUMBER_PREFIX.exec(draft.amount.trim())?.[0];
  return { ...draft, unit, amount: isBareAmount(draft.amount) || number === undefined ? draft.amount : number };
}

const NUMBER_PREFIX = /^(\d+(\.\d+)?|\.\d+)/;

/** Why `bytes`, as parsed from what was typed, is not a limit the engine takes; `undefined` when it is one. */
export function rateProblem(bytes: number | null | undefined, field: ErrorField): string | undefined {
  if (typeof bytes !== "number") {
    return limitProblem(field, { name: "notARate" });
  }
  const isInRange = bytes >= RATE_RANGE.min && bytes <= RATE_RANGE.max;
  return isInRange ? undefined : limitProblem(field, { name: "outOfRange", ...RATE_RANGE });
}

const SETTING_UNITS: readonly (readonly [string, number])[] = [
  ["GB", 1_000_000_000],
  ["MB", 1_000_000],
  ["KB", 1_000],
];

/** A limit as the engine's settings write it, in the largest decimal unit that holds it exactly: `5MB`, `1500KB`. */
export function rateSetting(bytesPerSecond: number): string {
  const unit = SETTING_UNITS.find(([, size]) => bytesPerSecond % size === 0);
  return unit === undefined ? `${bytesPerSecond}B` : `${bytesPerSecond / unit[1]}${unit[0]}`;
}

/** Bytes per second for a limit the engine wrote; `null` for none or text that is not a rate. */
export function settingRate(text: string | undefined): number | null {
  return text === undefined ? null : (parseRate(text) ?? null);
}
