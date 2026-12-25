// The engine settings the preview starts with, with a value from every layer.

import type { SettingSource, SettingsView } from "../engine/rpc.gen";
import { BUILTIN_CATEGORIES } from "./categories";
import { ANIME, RETIRED } from "./categoryFieldJobs";

export type SettingsValues = Omit<SettingsView, "sources">;
export type SettingsKey = keyof SettingsValues;

/** The engine's defaults; a setting added to the schema fails the check until it has one. */
export const SETTING_DEFAULTS: SettingsValues = {
  "categories.builtin": BUILTIN_CATEGORIES,
  "categories.user": [],
  "checksum.sidecar_discovery": false,
  "history.retention": "forever",
  "clipboard.enabled": false,
  "clipboard.extensions": ["iso", "zip", "dmg", "exe", "msi", "7z", "rar"],
  "connections.global": 64,
  "connections.min_segment": "1 MiB",
  "connections.per_host": 16,
  "connections.per_job": 8,
  "connections.read_timeout": "30s",
  "connections.stall_after": "10s",
  "engine.idle_exit": "10m",
  "limits.download": undefined,
  "limits.presets": ["1MB", "5MB", "10MB"],
  "plugins.allow_sideload": true,
  "proxy.bypass": [],
  "proxy.manual.host": undefined,
  "proxy.manual.type": "http",
  "proxy.manual.port": undefined,
  "proxy.remote_dns": true,
  "proxy.manual.user": undefined,
  "proxy.manual.passwordSaved": false,
  "proxy.passwordRemoved": undefined,
  "proxy.mode": "system",
  "resume.on_remote_change": "restart",
  "retry.base": "1s",
  "retry.cap": "5m",
  "retry.max_after": "1h",
  "retry.max_attempts": 10,
  "storage.conflict": "rename",
  "storage.default_dir": "/Users/preview/Downloads",
  "storage.preallocate": "auto",
  "storage.sort_by_category": false,
  "telemetry.crash_reports": false,
  "tls.insecure_hosts": [],
  "update.channel": "stable",
  "update.check": true,
  "welcome.version": 0,
};

const DEFAULT_SOURCE: SettingSource = { layer: "default" };

/** What the engine reports of the proxy's password: read only, with no layer, and no setting to reset. */
export const READ_ONLY_KEYS: ReadonlySet<string> = new Set(["proxy.manual.passwordSaved", "proxy.passwordRemoved"]);

/** What the layers above the defaults set. */
const LAYERED: { values: Partial<SettingsValues>; sources: Partial<Record<SettingsKey, SettingSource>> } = {
  values: {
    "connections.per_job": 12,
    "connections.per_host": 4,
    "connections.global": 128,
    "retry.max_attempts": 20,
    "connections.read_timeout": "1m",
    "storage.default_dir": "/Users/preview/Stored",
    "tls.insecure_hosts": ["192.168.1.20", "nas.local"],
    "update.channel": "beta",
    "welcome.version": 1,
  },
  sources: {
    "connections.per_job": { layer: "file", origin: "config.toml" },
    "connections.per_host": { layer: "environment", origin: "BITWIRE_CONNECTIONS_PER_HOST" },
    "connections.global": { layer: "flag" },
    "retry.max_attempts": { layer: "stored" },
    "connections.read_timeout": { layer: "stored" },
    "storage.default_dir": { layer: "stored" },
    "tls.insecure_hosts": { layer: "stored" },
    "update.channel": { layer: "environment", origin: "BITWIRE_UPDATE_CHANNEL" },
    "welcome.version": { layer: "stored" },
  },
};

export function sampleSettings(): SettingsView {
  const keys = (Object.keys(SETTING_DEFAULTS) as SettingsKey[]).filter((key) => !READ_ONLY_KEYS.has(key));
  const sources = Object.fromEntries(keys.map((key) => [key, LAYERED.sources[key] ?? DEFAULT_SOURCE]));
  return { ...SETTING_DEFAULTS, ...LAYERED.values, sources } as SettingsView;
}

/** The sample settings with `hosts` as the insecure hosts, set by `source`. */
export function withInsecureHosts(hosts: string[], source: SettingSource): () => SettingsView {
  return () => {
    const settings = sampleSettings();
    return { ...settings, "tls.insecure_hosts": hosts, sources: { ...settings.sources, "tls.insecure_hosts": source } };
  };
}

/** The sample settings with the engine's download limit `text`, set by `source`. */
export function withDownloadLimit(text: string, source: SettingSource): () => SettingsView {
  return () => {
    const settings = sampleSettings();
    return { ...settings, "limits.download": text, sources: { ...settings.sources, "limits.download": source } };
  };
}

/** The sample settings with a download limit and presets, both set by `source`. */
export function withLimits(download: string | undefined, presets: string[], source: SettingSource): () => SettingsView {
  return () => {
    const settings = sampleSettings();
    return { ...settings, "limits.download": download, "limits.presets": presets, sources: { ...settings.sources, "limits.download": source, "limits.presets": source } };
  };
}

/** The sample settings with `storage.conflict` set to `policy` by `source`. */
export function withConflict(policy: SettingsValues["storage.conflict"], source: SettingSource): () => SettingsView {
  return () => {
    const settings = sampleSettings();
    return { ...settings, "storage.conflict": policy, sources: { ...settings.sources, "storage.conflict": source } };
  };
}

/** The sample settings with `history.retention` set to `text` by `source`. */
export function withRetention(text: string, source: SettingSource): () => SettingsView {
  return () => {
    const settings = sampleSettings();
    return { ...settings, "history.retention": text, sources: { ...settings.sources, "history.retention": source } };
  };
}

/** The sample settings with `text` as the idle time before the engine stops, set by `source`. */
export function withIdleExit(text: string, source: SettingSource): () => SettingsView {
  return () => {
    const settings = sampleSettings();
    return { ...settings, "engine.idle_exit": text, sources: { ...settings.sources, "engine.idle_exit": source } };
  };
}

/** The sample settings with checksum discovery turned on in Settings. */
export function withSidecarDiscovery(): SettingsView {
  const settings = sampleSettings();
  return { ...settings, "checksum.sidecar_discovery": true, sources: { ...settings.sources, "checksum.sidecar_discovery": { layer: "stored" } } };
}

/** Where the preview's managed policy lives, as the engine names it on Linux. */
const POLICY_FILE = "/etc/bitwire/policy.toml";

/** What the policy sets in the sample settings: a number, a switch, choices, a folder, a list, and the speed limits. */
const POLICY_VALUES: Partial<SettingsValues> = {
  "connections.per_job": 6,
  "storage.conflict": "fail",
  "update.check": false,
  "update.channel": "stable",
  "storage.default_dir": "/Users/preview/Managed",
  "tls.insecure_hosts": [],
  "limits.download": "5MB",
  "limits.presets": ["1MB", "5MB"],
  "engine.idle_exit": "never",
  "history.retention": "90d",
};

/** The sample settings with `POLICY_VALUES` locked by the managed policy. */
export function withPolicy(): SettingsView {
  const settings = sampleSettings();
  const locked = Object.keys(POLICY_VALUES).map((key) => [key, { layer: "policy", origin: POLICY_FILE }]);
  return { ...settings, ...POLICY_VALUES, sources: { ...settings.sources, ...Object.fromEntries(locked) } };
}

/** The sample settings with sorting by category on and a category of the person's, which the engine knows, and one it no longer does. */
export function withCategoryFolders(): SettingsView {
  const settings = sampleSettings();
  const stored = { layer: "stored" } as const;
  return {
    ...settings,
    "storage.default_dir": "/Users/preview/Downloads",
    "storage.sort_by_category": true,
    "categories.user": [ANIME, RETIRED],
    sources: { ...settings.sources, "storage.default_dir": stored, "storage.sort_by_category": stored, "categories.user": stored },
  };
}
