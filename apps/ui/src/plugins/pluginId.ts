// A plugin's id and the full name of one of its extensions (PLUGINS §3.1):
// reverse-DNS labels, so no id holds a slash, colon, quote, bracket, or
// underscore, and `plugin:<id>/<name>` reads one way.

const LABEL = /^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?$/;
const NAME = /^[a-z0-9-]{1,32}$/;
const MAX_ID = 128;
const PREFIX = "plugin:";

export function isPluginId(value: unknown): value is string {
  if (typeof value !== "string" || value.length > MAX_ID) {
    return false;
  }
  const labels = value.split(".");
  return labels.length >= 2 && labels.every((label) => LABEL.test(label));
}

export const isExtensionName = (value: unknown): value is string => typeof value === "string" && NAME.test(value);

/** One plugin's extension, as the API names it in full. */
export interface ExtensionRef {
  pluginId: string;
  extension: string;
}

export const extensionKey = (ref: ExtensionRef): string => `${PREFIX}${ref.pluginId}/${ref.extension}`;

/** The extension a full `plugin:<id>/<name>` names; none for anything else, `plugin:<id>` alone included. */
export function extensionOfKey(key: string): ExtensionRef | undefined {
  if (!key.startsWith(PREFIX)) {
    return undefined;
  }
  const [pluginId, extension, ...rest] = key.slice(PREFIX.length).split("/");
  const isWhole = rest.length === 0 && isPluginId(pluginId);
  return isWhole && isExtensionName(extension) ? { pluginId, extension } : undefined;
}
