// `plugin.getSettings` as the engine answers it (PLUGINS §7.5): a client
// without `admin` scope gets a `url` value's origin alone, as `urlOrigin`
// reads it; an `admin` client the whole address. The preview's engine and
// the shared `settingsReads` cases read settings through this.

import type { Field } from "../plugins/schema";
import { urlOrigin } from "../plugins/urlOrigin";
import type { PluginSettingsResult } from "../plugins/wire";

export type ClientScope = "read" | "admin";

/** The saved values a client of `scope` is sent. */
export function readSettings(fields: readonly Field[], values: Readonly<Record<string, unknown>>, scope: ClientScope): PluginSettingsResult {
  const isUrl = new Set(fields.filter((field) => field.type === "url").map((field) => field.id));
  const isReduced = scope !== "admin";
  const read = ([id, value]: [string, unknown]): [string, unknown] => [id, isReduced && isUrl.has(id) && typeof value === "string" ? urlOrigin(value) : value];
  return { values: Object.fromEntries(Object.entries(values).map(read)) };
}
