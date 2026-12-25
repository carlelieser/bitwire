import type { CountExpiredResult } from "../engine/rpc.gen";
import { keptOf } from "./retention";

const SECOND_SENTENCE = "once Bitwire has confirmed this computer's clock";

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
    return `Remove downloads older than ${count === "1" ? "1 day" : `${Number(count).toLocaleString()} days`} from history?`;
  }
  return `Remove all but the last ${count === "1" ? "download" : `${Number(count).toLocaleString()} downloads`} from history?`;
}

function minutesOf(count: number): string {
  return `${count} ${count === 1 ? "minute" : "minutes"}`;
}

function nowSentence(count: number): string {
  return count === 1 ? "1 download will be removed from history. The file stays." : `${count.toLocaleString()} downloads will be removed from history. The files stay.`;
}

function laterSentence(removal: Removal): string {
  const lead = removal.later === 1 ? "1" : removal.later.toLocaleString();
  const more = removal.now === 0 ? "" : " more";
  return `${lead}${more} will be removed ${SECOND_SENTENCE}, after about ${minutesOf(removal.minutes)} of running.`;
}

export function removalBody(removal: Removal): string {
  if (removal.later === 0) {
    return nowSentence(removal.now);
  }
  if (removal.now === 0) {
    return `No downloads are removed now. ${laterSentence(removal)} The files stay.`;
  }
  return `${nowSentence(removal.now)} ${laterSentence(removal)}`;
}
