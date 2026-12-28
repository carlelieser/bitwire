// What the speed limit form holds: an amount and a unit (FEATURES §5 "Tray
// and menu bar": a number field and KB/s or MB/s).

import { message } from "../i18n";
import { parseTypedRate } from "./rate";

export type RateUnit = "KB" | "MB";

export function rateUnits(): readonly { value: RateUnit; label: string }[] {
  return [
    { value: "KB", label: message("limits-unit-kb") },
    { value: "MB", label: message("limits-unit-mb") },
  ];
}

const SIZES: Readonly<Record<RateUnit, number>> = { KB: 1_000, MB: 1_000_000 };

export type Entry = { kind: "empty" } | { kind: "rate"; bytesPerSecond: number } | { kind: "invalid"; message: string };

export function notANumber(): string {
  return message("limits-not-a-number");
}

/** The amount and unit that write the limit in effect; MB/s from 1 MB/s up. */
export function fieldsFor(bytesPerSecond: number | null): { amount: string; unit: RateUnit } {
  if (bytesPerSecond === null) {
    return { amount: "", unit: "MB" };
  }
  const unit: RateUnit = bytesPerSecond >= SIZES.MB ? "MB" : "KB";
  return { amount: String(Number((bytesPerSecond / SIZES[unit]).toFixed(2))), unit };
}

export function readEntry(amount: string, unit: RateUnit): Entry {
  const text = amount.trim();
  if (text === "") {
    return { kind: "empty" };
  }
  const rate = parseTypedRate(text, unit);
  return typeof rate === "number" ? { kind: "rate", bytesPerSecond: rate } : { kind: "invalid", message: notANumber() };
}
