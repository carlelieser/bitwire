// A job as a plugin's `when` predicates see it (PLUGINS §7.3), from the job
// the engine reports and the plugin fields it carries.

import type { JobView } from "../engine/rpc.gen";
import type { JobFacts } from "./evaluate";
import type { JobPluginFields } from "./wire";

/** `job.host` and `job.scheme` of a link. */
export function urlParts(input: string): { host?: string; scheme?: string } {
  if (!URL.canParse(input)) {
    return {};
  }
  const url = new URL(input);
  return { scheme: url.protocol.slice(0, -1), ...(url.hostname === "" ? {} : { host: url.hostname }) };
}

/** The last extension of the name, lowercased, without its dot; none for a dot-file. */
export function extensionOf(name: string): string | undefined {
  const dot = name.lastIndexOf(".");
  return dot <= 0 || dot === name.length - 1 ? undefined : name.slice(dot + 1).toLowerCase();
}

function present<T>(entries: Record<string, T | undefined>): Record<string, T> {
  return Object.fromEntries(Object.entries(entries).filter(([, value]) => value !== undefined)) as Record<string, T>;
}

/** A plugin's own metadata on a job, read by its own keys only: a key such as `constructor` is the plugin's, not the object's. */
export function ownMeta(fields: JobPluginFields, pluginId: string): Readonly<Record<string, string>> {
  const all = fields.pluginMeta;
  const meta = all !== undefined && Object.hasOwn(all, pluginId) ? all[pluginId] : undefined;
  const entries = meta === undefined ? [] : Object.entries(meta).filter((entry): entry is [string, string] => typeof entry[1] === "string");
  return Object.assign(Object.create(null) as Record<string, string>, Object.fromEntries(entries));
}

/** What `job.<field>` reads for one plugin, whose own metadata alone is `job.meta`. */
export function jobFacts(job: JobView, fields: JobPluginFields, pluginId: string): JobFacts {
  const optional = present<string | number>({
    pausedReason: job.pausedReason,
    ext: extensionOf(job.name),
    mime: job.mime,
    size: job.totalBytes,
    category: job.category,
    adapter: fields.adapter,
    error: job.error?.kind,
    resources: fields.resources,
  });
  return { state: job.state, queue: job.queue, tags: [], meta: ownMeta(fields, pluginId), ...urlParts(job.input), ...optional };
}
