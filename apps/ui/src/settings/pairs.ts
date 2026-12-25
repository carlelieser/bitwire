// Settings that have to fit together (ARCHITECTURE §12.4).

import { engineData } from "../engine/errors";
import type { SettingLayer, SettingsPatchParams, StartWarning } from "../engine/rpc.gen";
import { message } from "../i18n";
import type { SectionId } from "./catalog";
import { sectionOf, settingLabel } from "./settingKeys";

const SOURCE: Record<SettingLayer, string> = {
  stored: "stored",
  default: "default",
  file: "file",
  policy: "policy",
  environment: "started",
  flag: "started",
};

const labelOrAnother = (key: string): string => settingLabel(key) ?? message("settings-another-setting");

export function pairRefusal(error: unknown, changes: SettingsPatchParams): string | undefined {
  const pair = engineData(error)?.pair;
  if (pair === undefined) {
    return undefined;
  }
  const written = pair.keys.find((key) => key in changes && key !== pair.other.key) ?? pair.keys[0];
  const id = written === pair.keys[0] ? "settings-pair-at-most" : "settings-pair-at-least";
  return message(id, { other: labelOrAnother(pair.other.key), value: pair.other.value, source: SOURCE[pair.other.source.layer] });
}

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
  return warning.keys.some((key) => sectionOf(key) === section) ? [pairLeftOut(warning.keys)] : [];
}

function pairLeftOut(keys: readonly string[]): string {
  const [first = "", second] = keys;
  if (second === undefined) {
    return message("settings-pair-warning-alone", { setting: labelOrAnother(first) });
  }
  return message("settings-pair-warning", { first: labelOrAnother(first), second: labelOrAnother(second) });
}

function categoryClash(names: readonly string[]): string {
  const [only] = names;
  if (names.length === 1 && only !== undefined) {
    return message("settings-category-clash", { name: only });
  }
  return message("settings-category-clashes", { names: names.join(", ") });
}
