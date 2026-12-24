// The settings of a data folder nobody has set up: the welcome flow shows.

import type { SettingSource, SettingsView } from "../engine/rpc.gen";
import { SETTING_DEFAULTS, type SettingsKey } from "./settings";

const DEFAULT_SOURCE: SettingSource = { layer: "default" };
const POLICY_SOURCE: SettingSource = { layer: "policy", origin: "/etc/bitwire/policy.toml" };

/** Every setting at its default, the welcome flow not yet finished. */
export function firstRunSettings(): SettingsView {
  const keys = Object.keys(SETTING_DEFAULTS) as SettingsKey[];
  return { ...SETTING_DEFAULTS, sources: Object.fromEntries(keys.map((key) => [key, DEFAULT_SOURCE])) } as SettingsView;
}

/** A first run where the managed policy fixes the download folder and the sorting. */
export function firstRunPolicySettings(): SettingsView {
  const settings = firstRunSettings();
  const fixed = { "storage.default_dir": "/Volumes/Shared/Downloads", "storage.sort_by_category": true } as const;
  return { ...settings, ...fixed, sources: { ...settings.sources, "storage.default_dir": POLICY_SOURCE, "storage.sort_by_category": POLICY_SOURCE } };
}

/** A first run where the managed policy fixes the mark at 0: the flow shows, and is closed for the run without writing it. */
export function firstRunPolicyMarkSettings(): SettingsView {
  const settings = firstRunSettings();
  return { ...settings, sources: { ...settings.sources, "welcome.version": POLICY_SOURCE } };
}
