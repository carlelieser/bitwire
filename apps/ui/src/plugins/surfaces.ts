// What each main-window surface shows of the plugins (FEATURES §5): context
// actions for the selected jobs, the palette's Plugin actions, the detail
// pane's panels, the list's columns, and a pause a plugin caused. Pure: the
// surfaces draw what these return.

import type { JobView } from "../engine/rpc.gen";
import { type PluginEntry, RUNNING } from "./contributions";
import { isOpenable } from "./effects";
import { holds, isShownFor, type PredicateSettings } from "./evaluate";
import { jobFacts, ownMeta } from "./facts";
import { savedValue } from "./form";
import { cleanJobPlugin } from "./pluginText";
import { shownText } from "./text";
import { urlOrigin } from "./urlOrigin";
import type { Column, ContextAction, Description, Field, Format, GlobalAction, JobPanel } from "./schema";
import type { JobPluginFields } from "./wire";

export type FieldsOf = (job: JobView) => JobPluginFields;

/** A loaded plugin that runs (enabled, or awaiting approval of an update) and whose description checked. */
export interface Contributor {
  id: string;
  name: string;
  description: Description;
  settings: PredicateSettings;
}

/** A secret reads `saved` or `''`, never its text, and a `url` its origin, whatever the client's scope (PLUGINS §7.5). */
function predicateSettings(fields: readonly Field[], saved: Readonly<Record<string, unknown>>): PredicateSettings {
  const read = (field: Field): [string, string | number | boolean][] => {
    const value = savedValue(saved, field.id);
    if (field.type === "secret") {
      return [[field.id, value === true ? "saved" : ""]];
    }
    if (field.type === "url") {
      return typeof value === "string" ? [[field.id, urlOrigin(value)]] : [];
    }
    const isScalar = typeof value === "string" || typeof value === "number" || typeof value === "boolean";
    return isScalar ? [[field.id, value]] : [];
  };
  return Object.fromEntries(fields.flatMap(read));
}

export function contributors(entries: readonly PluginEntry[]): Contributor[] {
  return entries.flatMap((entry) => {
    const description = entry.description;
    const isOn = RUNNING.has(entry.plugin.status) && description !== undefined;
    return isOn ? [{ id: entry.plugin.id, name: entry.plugin.name, description, settings: predicateSettings(description.settings, entry.settings ?? {}) }] : [];
  });
}

/** A context action and the selected jobs it acts on. */
export interface JobActionItem {
  pluginId: string;
  pluginName: string;
  action: ContextAction;
  jobIds: string[];
}

/** Each plugin's context actions whose `when` holds for every one of `jobs` (PLUGINS §7.3), acting on all of them. */
export function contextItems(plugins: readonly Contributor[], jobs: readonly JobView[], fieldsOf: FieldsOf): JobActionItem[] {
  return plugins.flatMap((plugin) => {
    const facts = jobs.map((job) => jobFacts(job, fieldsOf(job), plugin.id));
    const shown = jobs.length === 0 ? [] : plugin.description.contextActions.filter((action) => isShownFor(action.when, facts, plugin.settings));
    return shown.map((action) => ({ pluginId: plugin.id, pluginName: plugin.name, action, jobIds: jobs.map((job) => job.id) }));
  });
}

/** A global action the palette lists. */
export interface GlobalItem {
  pluginId: string;
  pluginName: string;
  action: GlobalAction;
}

export function paletteItems(plugins: readonly Contributor[]): GlobalItem[] {
  return plugins.flatMap((plugin) => plugin.description.globalActions.filter((action) => action.placement === "palette").map((action) => ({ pluginId: plugin.id, pluginName: plugin.name, action })));
}

/** A panel row's value, cleaned and cut as a value; a row the job has no value for is left out. */
export interface PanelRowValue {
  label: string;
  value: string;
  format: Format;
  /** A `url` row's whole address, when it is one the client opens. */
  link?: string;
}

function rowValue(row: JobPanel["rows"][number], value: string): PanelRowValue {
  const shown = { label: row.label, value: shownText(value, "value"), format: row.format };
  return row.format === "url" && isOpenable(value) ? { ...shown, link: value } : shown;
}

export interface PanelView {
  key: string;
  pluginName: string;
  panel: JobPanel;
  rows: PanelRowValue[];
}

/** The panels whose `when` holds for `job`, with the rows it has values for. */
export function panelsFor(plugins: readonly Contributor[], job: JobView, fields: JobPluginFields): PanelView[] {
  return plugins.flatMap((plugin) => {
    const facts = jobFacts(job, fields, plugin.id);
    const meta = ownMeta(fields, plugin.id);
    const shown = plugin.description.jobPanels.filter((panel) => panel.when === undefined || holds(panel.when, { job: facts, selectionCount: 1, settings: plugin.settings }));
    return shown.flatMap((panel) => {
      const rows = panel.rows.flatMap((row) => {
        const value = meta[row.metaKey];
        return value === undefined ? [] : [rowValue(row, value)];
      });
      return rows.length === 0 ? [] : [{ key: `${plugin.id}/${panel.id}`, pluginName: plugin.name, panel, rows }];
    });
  });
}

/** A plugin column as the column picker would list it, under its plugin's name. */
export interface PluginColumn {
  key: string;
  pluginId: string;
  pluginName: string;
  column: Column;
}

export function columnsOf(plugins: readonly Contributor[]): PluginColumn[] {
  return plugins.flatMap((plugin) => plugin.description.columns.map((column) => ({ key: `plugin:${plugin.id}:${column.id}`, pluginId: plugin.id, pluginName: plugin.name, column })));
}

/** A column's value for a job, cleaned and cut as a value (PLUGINS §7.5); blank when the job carries none. */
export function columnValue(column: PluginColumn, fields: JobPluginFields): string | undefined {
  const value = ownMeta(fields, column.pluginId)[column.column.metaKey];
  return value === undefined ? undefined : shownText(value, "value");
}

/** A pause or a sign-in failure a plugin caused, and what fixes it (FEATURES §5 "Overview"). */
export type PluginPause =
  | { kind: "answer"; pluginId: string; pluginName: string; form: unknown }
  | { kind: "turnOn"; pluginId: string; pluginName: string }
  | { kind: "signIn"; pluginId: string; pluginName: string; actionId: string };

/** An `auth_required` failure the job's plugin reported, which its `signInAction` answers while it runs. */
function signInFailure(job: JobView, plugin: { id: string; name: string }, running: readonly Contributor[]): PluginPause | undefined {
  const actionId = running.find((each) => each.id === plugin.id)?.description.signInAction;
  const isFixable = job.state === "failed" && job.error?.kind === "auth_required" && actionId !== undefined;
  return isFixable ? { kind: "signIn", pluginId: plugin.id, pluginName: plugin.name, actionId } : undefined;
}

export function pluginPause(job: JobView, fields: JobPluginFields, running: readonly Contributor[] = []): PluginPause | undefined {
  const plugin = fields.plugin === undefined ? undefined : cleanJobPlugin(fields.plugin);
  if (plugin === undefined) {
    return undefined;
  }
  if (job.state !== "paused") {
    return signInFailure(job, plugin, running);
  }
  if (job.pausedReason === "input_required" && fields.inputForm !== undefined) {
    return { kind: "answer", pluginId: plugin.id, pluginName: plugin.name, form: fields.inputForm };
  }
  return job.pausedReason === "adapter_disabled" ? { kind: "turnOn", pluginId: plugin.id, pluginName: plugin.name } : undefined;
}
