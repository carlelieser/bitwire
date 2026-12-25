// The row each engine setting has in Settings, so a refusal can name the
// setting by its label and never by its key (P-109, #402).

import type { SettingsPatchParams } from "../engine/rpc.gen";
import { engineData, withoutStop } from "../engine/errors";
import { message } from "../i18n";
import { labelOf, type SectionId } from "./catalog";
import type { SettingsKey } from "./engine";

type Row = readonly [SectionId, string];

/** The row that shows each setting, by its place in the catalogue; `undefined` for one no row shows. A new setting fails to compile here until it is listed. */
const ROW_OF: Readonly<Record<SettingsKey, Row | undefined>> = {
  "categories.builtin": ["categories", "builtin"],
  "categories.user": ["categories", "user"],
  "checksum.sidecar_discovery": ["downloads", "publishedChecksums"],
  "clipboard.enabled": ["general", "clipboard"],
  "clipboard.extensions": ["general", "clipboard"],
  "connections.global": ["connections", "total"],
  "connections.min_segment": ["connections", "minSegment"],
  "connections.per_host": ["connections", "perHost"],
  "connections.per_job": ["connections", "perJob"],
  "connections.read_timeout": ["connections", "readTimeout"],
  "connections.stall_after": ["connections", "stallAfter"],
  "engine.idle_exit": ["advanced", "idleExit"],
  "history.retention": ["downloads", "history"],
  "limits.download": ["limits", "download"],
  "limits.presets": ["limits", "presets"],
  "plugins.allow_sideload": undefined,
  "proxy.bypass": ["proxies", "bypass"],
  "proxy.manual.host": ["proxies", "host"],
  "proxy.manual.port": ["proxies", "port"],
  "proxy.manual.type": ["proxies", "type"],
  "proxy.manual.user": undefined,
  "proxy.mode": ["proxies", "mode"],
  "proxy.remote_dns": ["proxies", "remoteDns"],
  "resume.on_remote_change": ["advanced", "onRemoteChange"],
  "retry.base": undefined,
  "retry.cap": undefined,
  "retry.max_after": ["connections", "maxAfter"],
  "retry.max_attempts": ["connections", "maxAttempts"],
  "storage.conflict": ["downloads", "conflict"],
  "storage.default_dir": ["general", "folder"],
  "storage.preallocate": ["advanced", "preallocate"],
  "storage.sort_by_category": ["general", "sortByCategory"],
  "telemetry.crash_reports": undefined,
  "tls.insecure_hosts": ["advanced", "insecureHosts"],
  "update.channel": ["general", "updateChannel"],
  "update.check": ["general", "updateCheck"],
  "welcome.version": undefined,
};

/** Every setting the engine keeps. */
export const SETTING_KEYS = Object.keys(ROW_OF) as SettingsKey[];

/** A key, with the place in a list a category's refusal adds: `categories.user[2].folder`. */
const KEY = new RegExp(`(${[...SETTING_KEYS].sort((a, b) => b.length - a.length).map((key) => key.replaceAll(".", "\\.")).join("|")})(?:\\[\\d+\\](?:\\.\\w+)?)?(\\s*)`, "g");

/** The section whose row shows `key`; `undefined` when no row shows it. */
export function sectionOf(key: string): SectionId | undefined {
  return ROW_OF[key as SettingsKey]?.[0];
}

/** `key`'s label in Settings, as its row shows it; `undefined` when no row shows it. */
export function settingLabel(key: string): string | undefined {
  const row = ROW_OF[key as SettingsKey];
  return row === undefined ? undefined : labelOf(row[0], row[1]);
}

/** The engine's reason with no closing period and no setting key: its first word is the key of the setting it is about, which is taken out; any other key it names is that setting's label, or "another setting" when Settings has no row for it (#673). */
export function withoutKeys(text: string): string {
  const named = text.replace(KEY, (_found, key: string, space: string, offset: number) => (offset === 0 ? "" : `${settingLabel(key) ?? message("settings-another-setting")}${space}`));
  return withoutStop(named.trim());
}

/** The setting a refusal of `changes` is about: the key the refusal names, else the one the patch held, else the one the engine's text begins with. */
export function refusedKey(error: unknown, changes: SettingsPatchParams, text: string): string | undefined {
  const data = engineData(error);
  const named = [data?.path, data?.field].find((name) => name !== undefined && name in ROW_OF);
  const held = Object.keys(changes);
  const first = held.find((key) => text.startsWith(key));
  return named ?? (held.length === 1 ? held[0] : first);
}
