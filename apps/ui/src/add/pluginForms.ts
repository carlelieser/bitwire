// The add dialog's plugin sections and their values (PLUGINS §7.5 "The add
// dialog"): which sections each row shows from what its probe said, one
// form per row's section and one per `batch` step, their option sources,
// what each row sends with `job.add`, and the engine's refusals of them.
// Nothing is kept once the dialog closes.

import { createEffect, createMemo, createSignal, onCleanup } from "solid-js";

import { entryPluginFields, type RowPlugins, rowFacts, rowSections, refusedValue, type Section } from "../plugins/addFields";
import { pluginValueRefusal } from "../plugins/addPath";
import type { Plugins } from "../plugins/context";
import { carryOver, edit as editForm, type FormState, pluginValues, problemsOf, refused, shownFields, startForm } from "../plugins/form";
import { OptionsLoader, type OptionsState } from "../plugins/options";
import type { FieldValue } from "../plugins/schema";
import type { FormView } from "../plugins/session";
import type { AddEntryPluginFields } from "../plugins/wire";
import { displayName, type Entry, toAdd } from "./model";
import { AddFailure } from "./submit";

/** A section as the dialog draws it, with its form and what the engine said of it as a whole. */
export interface SectionView {
  section: Section;
  /** Names the form among the dialog's: a row's, or the one a `batch` step shares. */
  target: string;
  view: FormView;
  /** The engine's refusal of the section as a whole, until it is edited. */
  refusal?: string;
  /** Unique on the page, for the fields' ids. */
  idPrefix: string;
}

/** Why a row can't be added yet, and whose section holds the reason. */
export interface PluginBlocker {
  text: "Options refused" | "Options not valid";
  plugin: string;
}

export interface AddPlugins {
  rowSections: (input: string) => SectionView[];
  /** Plugins the row's probe named that are turned off. */
  rowOff: (input: string) => string[];
  /** Each `batch` step's section, with how many rows to be added run it. */
  shared: () => (SectionView & { rows: number })[];
  edit: (target: string, fieldId: string, value: FieldValue) => void;
  retryOptions: (target: string, fieldId: string) => void;
  /** What the row's `job.add` entry carries. */
  fieldsOf: (entry: Entry) => AddEntryPluginFields;
  blocker: (entry: Entry) => PluginBlocker | undefined;
  blocksShared: () => boolean;
  /** Puts a refusal of plugin values where it belongs; false for any other refusal. */
  refuse: (error: unknown) => boolean;
}

/** No plugins: the dialog is as it is without them. */
export const NO_PLUGINS: AddPlugins = {
  rowSections: () => [],
  rowOff: () => [],
  shared: () => [],
  edit: () => undefined,
  retryOptions: () => undefined,
  fieldsOf: () => ({}),
  blocker: () => undefined,
  blocksShared: () => false,
  refuse: () => false,
};

const NONE: RowPlugins = { sections: [], off: [] };
const rowTarget = (input: string, key: string) => `${input}\n${key}`;
const sharedTarget = (key: string) => `\n${key}`;

function probeOf(entry: Entry) {
  return entry.status.kind === "ready" || entry.status.kind === "refused" ? entry.status.probe : undefined;
}

/** Each row's sections; a row being probed again keeps the ones it had until the answer comes. */
function createLayout(plugins: Plugins, entries: () => readonly Entry[]) {
  return createMemo<ReadonlyMap<string, RowPlugins>>((previous) => {
    const all = plugins.entries();
    const rows = entries().map((entry) => {
      const probe = probeOf(entry);
      const kept = entry.status.kind === "checking" ? previous.get(entry.input) : undefined;
      return [entry.input, probe === undefined ? (kept ?? NONE) : rowSections(all, plugins.gateway.probeFields(probe))] as const;
    });
    return new Map(rows);
  }, new Map());
}

/** The form a section has now: as edited, carried over to a plugin's new fields, else at its defaults. */
function formOf(stored: FormState | undefined, section: Section): FormState {
  if (stored === undefined) {
    return startForm(section.fields);
  }
  return stored.fields === section.fields ? stored : carryOver(stored, section.fields);
}

/** The options of the forms shown, each asked of its plugin's source as its values settle. */
function createOptions(plugins: Plugins, shown: () => readonly SectionView[]) {
  const [states, setStates] = createSignal<ReadonlyMap<string, ReadonlyMap<string, OptionsState>>>(new Map());
  const loaders = new Map<string, OptionsLoader>();
  const loaderOf = (target: string, pluginId: string) => {
    const found = loaders.get(target) ?? new OptionsLoader({ gateway: plugins.gateway, scheduler: plugins.scheduler, pluginId, onChange: (fieldId, state) => setStates((all) => new Map([...all, [target, new Map([...(all.get(target) ?? []), [fieldId, state]])]])) });
    loaders.set(target, found);
    return found;
  };
  createEffect(() => {
    const views = shown();
    for (const [target, loader] of loaders) {
      if (!views.some((each) => each.target === target)) {
        loader.stop();
        loaders.delete(target);
      }
    }
    for (const each of views) {
      const sources = shownFields(each.view.form).filter((field) => "options" in field && field.options.kind === "source").map((field) => field.id);
      if (sources.length > 0 || loaders.has(each.target)) {
        loaderOf(each.target, each.section.pluginId).show(sources, pluginValues(each.view.form));
      }
    }
  });
  onCleanup(() => loaders.forEach((loader) => loader.stop()));
  return { of: (target: string) => states().get(target) ?? new Map<string, OptionsState>(), retry: (target: string, fieldId: string) => loaders.get(target)?.retry(fieldId) };
}

const loadedOf = (options: ReadonlyMap<string, OptionsState>) => new Map([...options].flatMap(([id, state]) => (state.kind === "loaded" ? [[id, state.choices] as const] : [])));

/** Whether what a section would send passes the client's checks and the engine's. */
function isValid(each: SectionView): boolean {
  return problemsOf(each.view.form, loadedOf(each.view.options)).size === 0 && refusedValue(each.section.fields, pluginValues(each.view.form)) === undefined;
}

const isRefused = (each: SectionView) => each.refusal !== undefined || each.view.form.refusals.size > 0;

function blockerOf(views: readonly SectionView[]): PluginBlocker | undefined {
  const refusedOne = views.find(isRefused);
  if (refusedOne !== undefined) {
    return { text: "Options refused", plugin: refusedOne.section.pluginName };
  }
  const invalid = views.find((each) => !isValid(each));
  return invalid === undefined ? undefined : { text: "Options not valid", plugin: invalid.section.pluginName };
}

export interface AddPluginsDeps {
  plugins: Plugins;
  entries: () => readonly Entry[];
  queue: () => string | undefined;
}

/** The forms behind the sections, and the views drawn from them. */
function createSections(deps: AddPluginsDeps) {
  const layout = createLayout(deps.plugins, deps.entries);
  const [forms, setForms] = createSignal<ReadonlyMap<string, FormState>>(new Map());
  const [wholes, setWholes] = createSignal<ReadonlyMap<string, string>>(new Map());
  const options = createOptions(deps.plugins, () => allViews());
  const ids = new Map<string, number>();
  const idOf = (target: string) => ids.get(target) ?? (ids.set(target, ids.size).get(target) as number);
  const viewOf = (target: string, section: Section, job: FormState["job"]): SectionView => {
    const form = { ...formOf(forms().get(target), section), isSubmitted: true, ...(job === undefined ? {} : { job }) };
    const whole = wholes().get(target);
    return { section, target, idPrefix: `add-plugin-${idOf(target)}`, view: { form, options: options.of(target), pending: { kind: "none" }, availability: "open" }, ...(whole === undefined ? {} : { refusal: whole }) };
  };
  const factsOf = (entry: Entry) => {
    const probe = probeOf(entry);
    return rowFacts({ input: entry.input, name: displayName(entry), mime: probe?.mime, size: probe?.size, queue: deps.queue() });
  };
  const sectionsOf = (entry: Entry) => (layout().get(entry.input) ?? NONE).sections;
  const ownViews = (entry: Entry) => sectionsOf(entry).filter((section) => !section.isShared).map((section) => viewOf(rowTarget(entry.input, section.key), section, factsOf(entry)));
  const sharedOf = (entry: Entry) => sectionsOf(entry).filter((section) => section.isShared);
  const shared = createMemo(() => sharedViews(toAdd(deps.entries()), sharedOf, viewOf));
  const allViews = () => [...deps.entries().flatMap(ownViews), ...shared()];
  const rowsOf = (key: string) => toAdd(deps.entries()).filter((entry) => sharedOf(entry).some((section) => section.key === key));
  const edit = (target: string, fieldId: string, value: FieldValue) => {
    const view = allViews().find((each) => each.target === target);
    if (view !== undefined) {
      setForms((all) => new Map([...all, [target, editForm(formOf(all.get(target), view.section), fieldId, value)]]));
      setWholes((all) => new Map([...all].filter(([key]) => key !== target)));
    }
  };
  const findView = (target: string) => allViews().find((each) => each.target === target);
  return { layout, options, ownViews, sharedOf, shared, rowsOf, edit, refuse: (error: unknown) => refuseWith(error, { layout, viewOf: findView, setForms, setWholes }) };
}

export function createAddPlugins(deps: AddPluginsDeps): AddPlugins {
  const state = createSections(deps);
  const sentBy = (entry: Entry) => [...state.ownViews(entry), ...state.shared().filter((each) => state.sharedOf(entry).some((section) => section.key === each.section.key))];
  return {
    rowSections: (input) => {
      const entry = deps.entries().find((each) => each.input === input);
      return entry === undefined ? [] : state.ownViews(entry);
    },
    rowOff: (input) => (state.layout().get(input) ?? NONE).off,
    shared: () => state.shared().map((each) => ({ ...each, rows: state.rowsOf(each.section.key).length })),
    edit: state.edit,
    retryOptions: (target, fieldId) => state.options.retry(target, fieldId),
    fieldsOf: (entry) => entryPluginFields(sentBy(entry).map((each) => ({ section: each.section, values: pluginValues(each.view.form) }))),
    blocker: (entry) => (toAdd([entry]).length === 0 ? undefined : blockerOf(state.ownViews(entry))),
    blocksShared: () => blockerOf(state.shared().filter((each) => state.rowsOf(each.section.key).length > 0)) !== undefined,
    refuse: state.refuse,
  };
}

/** One view per `batch` step any row to be added runs, in the order rows name them. */
function sharedViews(rows: readonly Entry[], sharedOf: (entry: Entry) => Section[], viewOf: (target: string, section: Section, job: undefined) => SectionView): SectionView[] {
  const byKey = new Map<string, Section>();
  rows.flatMap(sharedOf).forEach((section) => byKey.has(section.key) || byKey.set(section.key, section));
  return [...byKey.values()].map((section) => viewOf(sharedTarget(section.key), section, undefined));
}

interface RefuseDeps {
  layout: () => ReadonlyMap<string, RowPlugins>;
  viewOf: (target: string) => SectionView | undefined;
  setForms: (change: (all: ReadonlyMap<string, FormState>) => ReadonlyMap<string, FormState>) => void;
  setWholes: (change: (all: ReadonlyMap<string, string>) => ReadonlyMap<string, string>) => void;
}

/** A refused value shows under its field; a refusal of the whole set at the top of its section. */
function refuseWith(error: unknown, deps: RefuseDeps): boolean {
  const failed = error instanceof AddFailure ? error.failed : [];
  const found = pluginValueRefusal(error instanceof AddFailure ? error.cause : error);
  const row = found === undefined ? undefined : failed[found.entry];
  if (found === undefined || row === undefined) {
    return false;
  }
  const key = found.field === "answers" ? `answers:${found.key}` : found.key;
  const section = deps.layout().get(row.input)?.sections.find((each) => each.key === key);
  const view = section === undefined ? undefined : deps.viewOf(section.isShared ? sharedTarget(key) : rowTarget(row.input, key));
  if (view === undefined) {
    return false;
  }
  const isField = found.fieldId !== undefined && view.section.fields.some((field) => field.id === found.fieldId);
  if (isField) {
    deps.setForms((all) => new Map([...all, [view.target, refused(view.view.form, new Map([[found.fieldId as string, found.message]]))]]));
  } else {
    deps.setWholes((all) => new Map([...all, [view.target, found.message]]));
  }
  return true;
}
