/** Builds each browser's manifest from the base file and its overlay (A-102 A1). */
import { parse } from "smol-toml";

export type Browser = "chromium" | "firefox";

export type Manifest = Record<string, unknown>;

export interface ExtensionIds {
  chromium: { dev: string; dev_key: string };
  firefox: { gecko: string };
}

export interface ManifestSources {
  base: Manifest;
  overlay: Manifest;
  ids: ExtensionIds;
  packageVersion: string;
}

const VERSION = /^(\d+\.\d+\.\d+)(?:-(.+))?$/;

/** A manifest version is up to four dotted numbers, so a pre-release moves to `version_name`. */
export function manifestVersion(packageVersion: string): { version: string; versionName?: string } {
  const match = VERSION.exec(packageVersion);
  if (match === null) throw new Error(`manifest version: "${packageVersion}" is not major.minor.patch[-pre-release]`);
  const [, version, preRelease] = match;
  return preRelease === undefined ? { version: version! } : { version: version!, versionName: packageVersion };
}

function isManifest(value: unknown): value is Manifest {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function merge(base: Manifest, overlay: Manifest): Manifest {
  const merged: Manifest = { ...base };
  for (const [key, value] of Object.entries(overlay)) {
    const current = merged[key];
    merged[key] = isManifest(current) && isManifest(value) ? merge(current, value) : structuredClone(value);
  }
  return merged;
}

function browserFields(sources: ManifestSources, browser: Browser): Manifest {
  const { version, versionName } = manifestVersion(sources.packageVersion);
  if (browser === "firefox") {
    return { version, browser_specific_settings: { gecko: { id: sources.ids.firefox.gecko } } };
  }
  const name = versionName === undefined ? {} : { version_name: versionName };
  return { version, ...name, key: sources.ids.chromium.dev_key };
}

export function buildManifest(sources: ManifestSources, browser: Browser): Manifest {
  return merge(merge(sources.base, sources.overlay), browserFields(sources, browser));
}

function field(table: unknown, tableName: string, key: string): string {
  const value = isManifest(table) ? table[key] : undefined;
  if (typeof value !== "string" || value === "") {
    throw new Error(`extension ids: ${tableName}.${key} is missing or not text`);
  }
  return value;
}

export function parseIds(toml: string): ExtensionIds {
  const { chromium, firefox } = parse(toml);
  return {
    chromium: { dev: field(chromium, "chromium", "dev"), dev_key: field(chromium, "chromium", "dev_key") },
    firefox: { gecko: field(firefox, "firefox", "gecko") },
  };
}
