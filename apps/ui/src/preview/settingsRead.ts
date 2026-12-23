// `plugin.getSettings` as the engine answers it (PLUGINS §7.5): a `url`
// value never carries a user name or password at any scope, as one saved
// before that rule is cleaned and named in `userInfoRemoved`; a client
// without `admin` scope gets a `url` value's origin alone, as `urlOrigin`
// reads it. The preview's engine and the shared `settingsReads` cases read
// settings through this.

import type { Field } from "../plugins/schema";
import { urlOrigin } from "../plugins/urlOrigin";
import type { PluginSettingsResult } from "../plugins/wire";

export type ClientScope = "read" | "admin";

/** The address without its user name and password; `undefined` when it had neither. */
function withoutUserInfo(text: string): string | undefined {
  const url = URL.canParse(text) ? new URL(text) : undefined;
  if (url === undefined || (url.username === "" && url.password === "")) {
    return undefined;
  }
  url.username = "";
  url.password = "";
  return url.href;
}

/** The saved values a client of `scope` is sent. */
export function readSettings(fields: readonly Field[], values: Readonly<Record<string, unknown>>, scope: ClientScope): PluginSettingsResult {
  const isUrl = new Set(fields.filter((field) => field.type === "url").map((field) => field.id));
  const userInfoRemoved: string[] = [];
  const read = ([id, value]: [string, unknown]): [string, unknown] => {
    if (!isUrl.has(id) || typeof value !== "string") {
      return [id, value];
    }
    const cleaned = withoutUserInfo(value);
    if (cleaned !== undefined) {
      userInfoRemoved.push(id);
    }
    const address = cleaned ?? value;
    return [id, scope === "admin" ? address : urlOrigin(address)];
  };
  const sent = Object.fromEntries(Object.entries(values).map(read));
  return userInfoRemoved.length === 0 ? { values: sent } : { values: sent, userInfoRemoved };
}
