import type { CountExpiredResult } from "../engine/rpc.gen";
import { keptOf } from "./retention";
import { message } from "../i18n";

export interface Removal {
  now: number;
  later: number;
  minutes: number;
}

/** `undefined` when nothing is removed now or later, so the value is set at once. */
export function removalOf(counted: CountExpiredResult): Removal | undefined {
  const later = Math.max(0, (counted.pending?.count ?? 0) - counted.count);
  if (counted.count === 0 && later === 0) {
    return undefined;
  }
  return { now: counted.count, later, minutes: Math.ceil((counted.pending?.remainingSeconds ?? 0) / 60) };
}

export function removalTitle(value: string): string {
  const { unit, count } = keptOf(value);
  if (unit === "days") {
    return count === "1" ? message("settings-removal-title-days-one") : message("settings-removal-title-days-many", { count: Number(count).toLocaleString() });
  }
  return count === "1" ? message("settings-removal-title-items-one") : message("settings-removal-title-items-many", { count: Number(count).toLocaleString() });
}

function minutesOf(count: number): string {
  return message(count === 1 ? "settings-minute-one" : "settings-minute-many", { count });
}

function nowSentence(count: number): string {
  return count === 1 ? message("settings-removal-now-one") : message("settings-removal-now-many", { count: count.toLocaleString() });
}

function laterSentence(removal: Removal): string {
  const lead = removal.later === 1 ? "1" : removal.later.toLocaleString();
  const more = removal.now === 0 ? "" : " more";
  return message("settings-removal-later", { lead, more, sentence: message("settings-removal-second-sentence"), minutes: minutesOf(removal.minutes) });
}

export function removalBody(removal: Removal): string {
  if (removal.later === 0) {
    return nowSentence(removal.now);
  }
  if (removal.now === 0) {
    return message("settings-removal-none-now", { later: laterSentence(removal) });
  }
  return message("settings-removal-both", { now: nowSentence(removal.now), later: laterSentence(removal) });
}
