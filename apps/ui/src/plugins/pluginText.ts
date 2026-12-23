// Plugin-chosen words that arrive outside documents (PLUGINS §7.5): what
// `plugin.list` and `plugin.logs` say about a plugin, the plugin a job names,
// and the words of a plugin's refusal. Each is cleaned and cut once, where it
// is read, so every surface after that shows only text.

import { reasonOf } from "../engine/errors";
import { shownText } from "./text";
import type { CapabilityScope, CapabilityView, PluginLogEntry, PluginLogsResult, PluginView } from "./wire";

/** Entries of one list in a capability's scope, or of a log, that are kept. */
export const LIST_BOUNDS = { scope: 64, logEntries: 200, tasks: 64 } as const;

const label = (text: string) => shownText(text, "label");
const labels = (texts: readonly string[] | undefined) => texts?.slice(0, LIST_BOUNDS.scope).map(label);

function cleanScope(scope: CapabilityScope): CapabilityScope {
  const { hosts, keys, purpose, programs, folders, fieldHosts, ...rest } = scope;
  const cleaned = {
    hosts: labels(hosts),
    keys: labels(keys),
    purpose: purpose === undefined ? undefined : shownText(purpose, "prose"),
    programs: labels(programs),
    folders: folders?.slice(0, LIST_BOUNDS.scope).map((folder) => shownText(folder, "value")),
    fieldHosts: fieldHosts?.slice(0, LIST_BOUNDS.scope).map((entry) => ({ fieldId: entry.fieldId, host: label(entry.host), ...(entry.port === undefined ? {} : { port: entry.port }) })),
  };
  return { ...rest, ...Object.fromEntries(Object.entries(cleaned).filter(([, value]) => value !== undefined)) };
}

const cleanCapability = (capability: CapabilityView): CapabilityView => ({ ...capability, scope: cleanScope(capability.scope) });

function cleanUpdate(update: NonNullable<PluginView["update"]>): NonNullable<PluginView["update"]> {
  const { newCapabilities, ...rest } = update;
  return { ...rest, version: label(update.version), ...(newCapabilities === undefined ? {} : { newCapabilities: newCapabilities.slice(0, LIST_BOUNDS.scope).map(cleanCapability) }) };
}

/** A `plugin.list` row as every surface shows it. */
export function cleanPluginView(view: PluginView): PluginView {
  const { readme, blockReason, publisher, update, license, ...rest } = view;
  return {
    ...rest,
    name: label(view.name),
    version: label(view.version),
    description: shownText(view.description, "prose"),
    capabilities: view.capabilities.map(cleanCapability),
    ...(readme === undefined ? {} : { readme: shownText(readme, "long") }),
    ...(license === undefined ? {} : { license: shownText(license, "value") }),
    ...(blockReason === undefined ? {} : { blockReason: shownText(blockReason, "prose") }),
    ...(publisher === undefined ? {} : { publisher: { ...publisher, name: label(publisher.name) } }),
    ...(update === undefined ? {} : { update: cleanUpdate(update) }),
  };
}

export type LogLevel = PluginLogEntry["level"];

/** The levels a log entry shows: a level outside them reads as `info`, so no other word reaches the page or a class name. */
const LOG_LEVELS: ReadonlyMap<string, LogLevel> = new Map<string, LogLevel>(["trace", "debug", "info", "warn", "error"].map((level) => [level, level as LogLevel]));

/** A task as the Activity tab shows it: `name` is what `plugin.run` is called with, `label` what is drawn. */
export interface ShownTask {
  name: string;
  label: string;
  lastRunAt?: number;
  nextRunAt?: number;
}

export type ShownLogs = Omit<PluginLogsResult, "tasks"> & { tasks: ShownTask[] };

/** `plugin.logs` as the Activity tab shows it: the newest entries, their levels from the fixed set, messages and task names cleaned. */
export function cleanLogs(logs: PluginLogsResult): ShownLogs {
  const entries = logs.entries.slice(-LIST_BOUNDS.logEntries).map((entry) => ({ at: entry.at, level: LOG_LEVELS.get(entry.level) ?? "info", message: shownText(entry.message, "prose") }));
  return { ...logs, entries, tasks: logs.tasks.slice(0, LIST_BOUNDS.tasks).map((task) => ({ ...task, label: label(task.name) })) };
}

/** The plugin a job names, by its name as shown. */
export const cleanJobPlugin = (plugin: { id: string; name: string }) => ({ id: plugin.id, name: label(plugin.name) });

/** A refusal's words, which a plugin may have written: cleaned and cut as prose. */
export const pluginReason = (error: unknown): string => shownText(reasonOf(error), "prose");
