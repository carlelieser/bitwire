// The fake engine's settings: patches and resets that respect the layers.

import type { SettingSource, SettingsPatchParams, SettingsView } from "../engine/rpc.gen";
import { refuseIfNotAllowed } from "./fakeAllowed";
import { checkDistinctNames, patchedCategories } from "./fakeCategories";
import type { EventBus } from "./events";
import { checkDataFolder } from "./fakeFull";
import { checkedRetention } from "./fakeHistory";
import { checkPair, type Held, heldBy, releasePair } from "./fakePairs";
import { checkedPresets, parsedRate, rateText } from "./fakeLimits";
import { checkProxyPatch } from "./fakeProxy";
import { folderBroken, refused, settingLocked, settingRefused } from "./refusals";
import { READ_ONLY_KEYS, SETTING_DEFAULTS, type SettingsKey } from "./settings";

const DEFAULT_SOURCE: SettingSource = { layer: "default" };
const ALL_KEYS = Object.keys(SETTING_DEFAULTS) as SettingsKey[];
/** What a reset of every key leaves, as the engine's `kept_by_reset_all`: the categories, and whether the welcome flow is finished. */
const KEPT_BY_RESET_ALL: ReadonlySet<string> = new Set(["categories.builtin", "categories.user", "welcome.version"]);
const PREFERENCES = ALL_KEYS.filter((key) => !KEPT_BY_RESET_ALL.has(key) && !READ_ONLY_KEYS.has(key));
/** What a saved password is bound to: a change of any deletes it, as the engine does. */
const PASSWORD_BOUND: readonly SettingsKey[] = ["proxy.manual.type", "proxy.manual.host", "proxy.manual.port", "proxy.manual.user"];
/** The most bytes `proxy.setPassword` takes. */
const MAX_PASSWORD_BYTES = 1024;

/** A host name or a bracketed IPv6 address, as the engine keeps them. */
const HOST = /^([a-z0-9_-]+(\.[a-z0-9_-]+)*|\[[0-9a-f:.]+\])$/;

/** A name of numbers alone is an IPv4 address to the engine, refused when a part is over 255. */
function isBadAddress(host: string): boolean {
  const parts = host.split(".");
  return parts.every((part) => /^\d+$/.test(part)) && parts.some((part) => Number(part) > 255);
}

/** The list as the engine keeps it: lower case, sorted, each once; refuses what is not a host by its place, never quoting it. */
function canonicalHosts(entries: readonly string[]): string[] {
  const hosts = entries.map((entry) => entry.toLowerCase());
  const invalid = hosts.findIndex((host) => !HOST.test(host) || isBadAddress(host));
  if (invalid >= 0) {
    throw settingRefused("tls.insecure_hosts", `entry ${invalid + 1} is not a host name or IP address`);
  }
  return [...new Set(hosts)].sort();
}

/** Layers a change cannot override. */
const FIXED: ReadonlySet<string> = new Set(["environment", "flag", "policy"]);

/** What the engine makes of a list of extensions: lower case, no dot, one letter or digit at least, none twice. */
function normalizeExtensions(values: readonly string[]): string[] {
  const kept = new Set<string>();
  for (const [index, value] of values.entries()) {
    const extension = value.trim().replace(/^\./, "").toLowerCase();
    if (!/^[a-z0-9]{1,16}$/.test(extension)) {
      throw new Error(`clipboard.extensions has entry ${index + 1}, which is not a file extension`);
    }
    kept.add(extension);
  }
  return [...kept];
}

/** `limits.download` as the engine keeps it: absent when unlimited. */
function downloadLimit(limit: string | null): string | undefined {
  if (limit === null || limit === "unlimited") {
    return undefined;
  }
  return rateText(parsedRate(limit, "limits.download"));
}

export class FakeSettings {
  private view: SettingsView;
  private readonly baseline: SettingsView;
  private readonly bus: EventBus;
  private held: Held;

  constructor(initial: SettingsView, bus: EventBus) {
    this.view = initial;
    this.baseline = initial;
    this.bus = bus;
    this.held = heldBy(initial);
  }

  get(): SettingsView {
    return this.view;
  }

  patch(params: SettingsPatchParams): SettingsView {
    const keys = Object.keys(params) as SettingsKey[];
    keys.forEach((key) => this.refuseIfFixed(key));
    Object.entries(params).forEach(([key, value]) => refuseIfNotAllowed(key, value));
    refuseFolder(params["storage.default_dir"]);
    checkDataFolder(Object.values(params));
    checkProxyPatch(params, this.view);
    checkPair(params, this.view, this.held);
    const released = releasePair(this.view, keys, this.held);
    const sources = { ...released.view.sources };
    for (const key of keys) {
      sources[key] = { layer: "stored" };
    }
    const extensions = params["clipboard.extensions"];
    const hosts = params["tls.insecure_hosts"];
    const { "limits.download": limit, "limits.presets": presets, "history.retention": retention, ...given } = params;
    const rest = unsetNulls(given);
    const hasCategories = "categories.builtin" in params || "categories.user" in params;
    const normalized = {
      ...rest,
      ...(hasCategories ? patchedCategories(params, this.view) : {}),
      ...(retention === undefined ? {} : { "history.retention": checkedRetention(retention) }),
      ...(limit === undefined ? {} : { "limits.download": downloadLimit(limit) }),
      ...(presets === undefined ? {} : { "limits.presets": checkedPresets(presets) }),
      ...(extensions === undefined ? {} : { "clipboard.extensions": normalizeExtensions(extensions) }),
      ...(hosts === undefined ? {} : { "tls.insecure_hosts": canonicalHosts(hosts) }),
    };
    this.held = released.held;
    return this.publish({ ...released.view, ...normalized, sources });
  }

  /** Every setting but the categories and `welcome.version` when no keys are given; one a variable, a flag, or the policy fixes is left as it is, and a named one the policy locks is refused. */
  reset(keys?: readonly string[]): SettingsView {
    const readOnly = keys?.find((key) => READ_ONLY_KEYS.has(key));
    if (readOnly !== undefined) {
      throw settingRefused(readOnly, "is not a setting");
    }
    const named = keys?.filter((key) => key in SETTING_DEFAULTS) as SettingsKey[] | undefined;
    named?.filter((key) => this.view.sources[key]?.layer === "policy").forEach((key) => this.refuseIfFixed(key));
    const targets = (named ?? PREFERENCES).filter((key) => !this.isFixed(key));
    const released = releasePair(this.view, targets, this.held);
    const sources = { ...released.view.sources };
    const values: Record<string, unknown> = {};
    for (const key of targets) {
      const isFromFile = this.baseline.sources[key]?.layer === "file";
      values[key] = isFromFile ? this.baseline[key] : SETTING_DEFAULTS[key];
      sources[key] = isFromFile ? (this.baseline.sources[key] ?? DEFAULT_SOURCE) : DEFAULT_SOURCE;
    }
    const next = { ...released.view, ...values, sources } as SettingsView;
    checkDistinctNames(next["categories.builtin"], next["categories.user"]);
    this.held = released.held;
    return this.publish(next);
  }

  /** As `proxy.setPassword`: refused while no user is set, empty, or too long; the password itself is never kept. */
  savePassword(password: string): SettingsView {
    if (password === "") {
      throw refused({ kind: "invalid_input", field: "password", detail: "password_empty" }, "password is empty");
    }
    if (new TextEncoder().encode(password).length > MAX_PASSWORD_BYTES) {
      const data = { kind: "invalid_input", field: "password", detail: "password_too_long" } as const;
      throw refused(data, `password may hold at most ${MAX_PASSWORD_BYTES} bytes`);
    }
    if (this.view["proxy.manual.user"] === undefined) {
      const data = { kind: "invalid_input", field: "proxy.manual.user", detail: "user_not_set" } as const;
      throw refused(data, "proxy.manual.user is not set");
    }
    return this.publish({ ...this.view, "proxy.manual.passwordSaved": true, "proxy.passwordRemoved": undefined });
  }

  /** As `proxy.clearPassword`. */
  clearPassword(): SettingsView {
    return this.publish({ ...this.view, "proxy.manual.passwordSaved": false });
  }

  private isFixed(key: string): boolean {
    return FIXED.has(this.view.sources[key]?.layer ?? "default");
  }

  private refuseIfFixed(key: string): void {
    const source = this.view.sources[key];
    if (source !== undefined && this.isFixed(key)) {
      throw settingLocked(key, source.layer, source.origin ?? "--set");
    }
  }

  private publish(changed: SettingsView): SettingsView {
    const next = withPassword(this.view, changed);
    const limit = next["limits.download"];
    const hasLimitChanged = limit !== this.view["limits.download"];
    this.view = next;
    this.bus.emit("settings.changed", { settings: next });
    if (hasLimitChanged) {
      this.bus.emit("engine.limits", limit === undefined ? {} : { download: parsedRate(limit, "limits.download") });
    }
    return next;
  }
}

/** `after` with what the engine makes of the password: an unset user drops it and the fact of a delete; a change of what it is bound to deletes it. */
function withPassword(before: SettingsView, after: SettingsView): SettingsView {
  if (after["proxy.manual.user"] === undefined) {
    return { ...after, "proxy.manual.passwordSaved": false, "proxy.passwordRemoved": undefined };
  }
  const isMoved = PASSWORD_BOUND.some((key) => before[key] !== after[key]);
  if (before["proxy.manual.passwordSaved"] && isMoved) {
    return { ...after, "proxy.manual.passwordSaved": false, "proxy.passwordRemoved": "write" };
  }
  return after;
}

function refuseFolder(folder: string | undefined): void {
  const broken = folderBroken(folder);
  if (broken !== undefined) {
    throw refused({ kind: "invalid_input", field: "storage.default_dir", path: "storage.default_dir", rule: broken.rule }, `storage.default_dir ${broken.reason}`);
  }
}

/** A `null` in a patch unsets its key: the engine leaves an unset key out. */
function unsetNulls<T extends object>(patch: T): { [K in keyof T]: Exclude<T[K], null> } {
  const entries = Object.entries(patch).map(([key, value]) => [key, value ?? undefined]);
  return Object.fromEntries(entries) as { [K in keyof T]: Exclude<T[K], null> };
}
