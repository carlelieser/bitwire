// Settings that have to fit together (P-159, ARCHITECTURE §12.4): the words of
// a write the engine refused because of the other one, and of what a start
// left out of the settings because they did not fit.

import { engineData } from "../engine/errors";
import type { PairMember, SettingLayer, SettingsPatchParams, StartWarning } from "../engine/rpc.gen";
import { message } from "../i18n";
import type { SectionId } from "./catalog";
import { sectionOf, settingLabel } from "./settingKeys";

/** Where the other setting's value comes from, as the messages tell them apart. */
const SOURCE: Record<SettingLayer, string> = {
  stored: "stored",
  default: "default",
  file: "file",
  policy: "policy",
  environment: "started",
  flag: "started",
};

/** The label a row gives `key`; a setting no row shows is "another setting" (P-159). */
const labelOrAnother = (key: string): string => settingLabel(key) ?? message("settings-another-setting");

/** A write refused because of the other setting of its pair, in the field's own words: what it can't be, and the other's value and where it comes from; `undefined` for any other refusal. */
export function pairRefusal(error: unknown, changes: SettingsPatchParams): string | undefined {
  const pair = engineData(error)?.pair;
  if (pair === undefined) {
    return undefined;
  }
  const written = pair.keys.find((key) => key in changes && key !== pair.other.key) ?? pair.keys[0];
  const id = written === pair.keys[0] ? "settings-pair-at-most" : "settings-pair-at-least";
  return message(id, { other: labelOrAnother(pair.other.key), value: pair.other.value, source: SOURCE[pair.other.source.layer] });
}

/** What the engine's start left out that `section` shows, one text each: the alerts at the top of it. */
export function startAlerts(warnings: readonly StartWarning[] | undefined, section: SectionId): string[] {
  return (warnings ?? []).flatMap((warning) => alertOf(warning, section));
}

function alertOf(warning: StartWarning, section: SectionId): string[] {
  if (warning.kind === "builtin_category_set_aside") {
    return section === "categories" ? [categoryClash(warning.names)] : [];
  }
  if (warning.kind === "config_not_private") {
    return [];
  }
  return warning.keys.some((key) => sectionOf(key) === section) ? [pairLeftOut(warning.keys, warning.other)] : [];
}

function pairLeftOut(keys: readonly string[], other: PairMember | undefined): string {
  const [first = "", second] = keys;
  if (second !== undefined) {
    return message("settings-pair-warning", { first: labelOrAnother(first), second: labelOrAnother(second) });
  }
  const label = other === undefined ? undefined : settingLabel(other.key);
  if (other === undefined || label === undefined) {
    return message("settings-pair-warning-alone-unlabelled", { setting: labelOrAnother(first) });
  }
  return message("settings-pair-warning-alone", { setting: labelOrAnother(first), other: label, value: other.value });
}

function categoryClash(names: readonly string[]): string {
  const [only] = names;
  if (names.length === 1 && only !== undefined) {
    return message("settings-category-clash", { name: only });
  }
  return message("settings-category-clashes", { names: names.join(", ") });
}
