// The fake engine's pair of timeouts that a start can leave out of the
// settings, and a write checked against the pair as it will be stored
// (ARCHITECTURE §12.4, #558).

import type { SettingSource, SettingsPatchParams, SettingsView } from "../engine/rpc.gen";
import { milliseconds } from "../settings/durations";
import { refused } from "./refusals";

const STALL = "connections.stall_after";
const READ = "connections.read_timeout";
const KEYS: readonly string[] = [STALL, READ];

/** The values a start left out, as the store still holds them: past each other, so the pair did not fit. */
const LEFT_OUT: Readonly<Record<string, string>> = { [STALL]: "20s", [READ]: "15s" };

const STORED: SettingSource = { layer: "stored" };

/** The stored values of the pair that the view's start warnings say were left out. */
export type Held = Readonly<Record<string, string>>;

export function heldBy(view: SettingsView): Held {
  const named = (view.startWarnings ?? []).flatMap((warning) => (warning.kind === "settings_pair_refused" ? warning.keys : []));
  return Object.fromEntries(Object.entries(LEFT_OUT).filter(([key]) => named.includes(key)));
}

/** Refuses a write of `written` that leaves the pair as it would be stored disagreeing: the other key is its stored value, held back or not, else the value in effect. */
export function checkPair(written: SettingsPatchParams, view: SettingsView, held: Held): void {
  const touched = KEYS.filter((key) => key in written);
  const stored = (key: string): string | undefined => (written as Record<string, string | undefined>)[key] ?? held[key] ?? (view as unknown as Record<string, string>)[key];
  const [stall, read] = [milliseconds(stored(STALL)), milliseconds(stored(READ))];
  if (touched.length === 0 || stall === undefined || read === undefined || stall < read) {
    return;
  }
  const other = touched.length === 1 && touched[0] === READ ? STALL : READ;
  const isStored = other in held || view.sources[other]?.layer === "stored";
  const source: SettingSource = isStored ? STORED : (view.sources[other] ?? { layer: "default" });
  const value = stored(other) ?? "";
  const reason = `${STALL} must be shorter than ${READ} (${value} from ${source.layer === "stored" ? "your settings" : "the default"})`;
  throw refused({ kind: "invalid_input", pair: { keys: [STALL, READ], other: { key: other, value, source } } }, reason);
}

/** The view once a write or a reset of `touched` has brought the left-out pair into force, whole, and the warning for it is withdrawn; the same view when it touches neither key, or nothing was left out. */
export function releasePair(view: SettingsView, touched: readonly string[], held: Held): { view: SettingsView; held: Held } {
  if (!touched.some((key) => KEYS.includes(key)) || Object.keys(held).length === 0) {
    return { view, held };
  }
  const sources = { ...view.sources };
  for (const key of Object.keys(held)) {
    sources[key] = STORED;
  }
  const warnings = (view.startWarnings ?? []).filter((warning) => warning.kind !== "settings_pair_refused" || !warning.keys.some((key) => KEYS.includes(key)));
  const { startWarnings: _left, ...rest } = view;
  const next = warnings.length === 0 ? rest : { ...rest, startWarnings: warnings };
  return { view: { ...next, ...held, sources } as SettingsView, held: {} };
}
