// A refusal names a setting by its row's label, never by its key (#402).

import type { SettingsPatchParams } from "../engine/rpc.gen";
import { engineData, withoutStop } from "../engine/errors";
import { message } from "../i18n";
import { labelOf, type SectionId } from "./catalog";
import type { SettingsKey } from "./engine";

type Row = readonly [SectionId, string];

/** A new setting fails to compile here until it is listed. */
const ROW_OF: Readonly<Record<SettingsKey, Row | undefined>> = {
  "capture.dialog": undefined,
  "capture.min_size": undefined,
  "capture.site_rules": undefined,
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
  "experimental.torrent_dht": ["advanced", "experimental"],
};

export const SETTING_KEYS = Object.keys(ROW_OF) as SettingsKey[];

/** A category's refusal adds the place in a list: `categories.user[2].folder`. */
const KEY = new RegExp(`(${[...SETTING_KEYS].sort((a, b) => b.length - a.length).map((key) => key.replaceAll(".", "\\.")).join("|")})(?:\\[\\d+\\](?:\\.\\w+)?)?(\\s*)`, "g");

export function sectionOf(key: string): SectionId | undefined {
  return ROW_OF[key as SettingsKey]?.[0];
}

export function settingLabel(key: string): string | undefined {
  const row = ROW_OF[key as SettingsKey];
  return row === undefined ? undefined : labelOf(row[0], row[1]);
}

/** The reason's first word is the key of the setting it is about, which is taken out; other keys become labels, or "another setting" when no row shows them (#673). */
export function withoutKeys(text: string): string {
  const named = text.replace(KEY, (_found, key: string, space: string, offset: number) => (offset === 0 ? "" : `${settingLabel(key) ?? message("settings-another-setting")}${space}`));
  return withoutStop(named.trim());
}

export function refusedKey(error: unknown, changes: SettingsPatchParams, text: string): string | undefined {
  const data = engineData(error);
  const named = [data?.path, data?.field].find((name) => name !== undefined && name in ROW_OF);
  const held = Object.keys(changes);
  const first = held.find((key) => text.startsWith(key));
  return named ?? (held.length === 1 ? held[0] : first);
}
