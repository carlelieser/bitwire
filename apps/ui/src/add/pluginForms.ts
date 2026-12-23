// The add dialog's plugin sections and their values (PLUGINS §7.5 "The add
// dialog"): a form per row's section and per batch's shared step, what each
// row and each call send with `job.add`, what holds Download back, and the
// engine's refusals of them. Nothing is kept once the dialog closes, and a
// row's values go when its link leaves the list.

import { createEffect, createMemo, createSignal, on, untrack } from "solid-js";

import { entryPluginFields, rowFacts, type Section, valuesByExtension } from "../plugins/addFields";
import { addValues } from "../plugins/addValues";
import type { Plugins } from "../plugins/context";
import type { JobFacts } from "../plugins/evaluate";
import { carryOver, edit as editForm, type FormState, problemsOf, shownProblems, startForm } from "../plugins/form";
import type { OptionsState } from "../plugins/options";
import type { FieldValue } from "../plugins/schema";
import type { FormView } from "../plugins/session";
import type { AddEntryPluginFields, ExtensionValues } from "../plugins/wire";
import { type Entry, toAdd, typedName } from "./model";
import { createPlan, plannedFacts } from "./plan";
import { type Asked, createSectionOptions } from "./pluginOptions";
import { type Batch, createRowPlugins, probeOf } from "./pluginRows";
import { createSharedIndex } from "./pluginShared";
import { createRefusals } from "./pluginRefusal";
import { createWaiting } from "./pluginWait";
import type { RowReader } from "./rows";
import { optionRow, rowLabel, sharedLabel } from "./pluginWords";
import { createTargetCache } from "./targetCache";

/** A section as the dialog draws it. */
export interface SectionView {
  section: Section;
  /** Names the form among the dialog's: a row's own, or one a batch shares. */
  target: string;
  view: FormView;
  /** The engine's refusal of the section as a whole, until the row is probed and planned again. */
  refusal?: string;
  /** Unique on the page, for the fields' ids. */
  idPrefix: string;
  /** The section's accessible name. */
  label: string;
}

/** A batch step's section, and the rows of its batch that run it. */
export interface SharedView extends SectionView {
  rows: number;
  batch: Batch;
  /** Whether rows of an earlier call run the same step, so these are said to be apart. */
  isLater: boolean;
}

/** Why a row can't be added yet, and whose section holds the reason. */
export interface PluginBlocker {
  text: "Options refused" | "Options not valid";
  plugin: string;
}

/** The plugins a row names whose fields it doesn't show, by why. */
export interface RowNotes {
  off: string[];
  undescribed: string[];
  /** Their descriptions didn't come in time for the last Download. */
  stalled: string[];
}

export interface AddPluginsDeps {
  plugins: Plugins;
  rows: RowReader;
  queue: () => string | undefined;
  /** The row whose own sections are drawn: the only one, or the one picked. */
  shown: () => Entry | undefined;
  /** Probes a row again, as after a refusal that says its probe is out of date. */
  reprobe: (input: string) => void;
}

const rowTarget = (input: string, key: string) => `row\n${input}\n${key}`;
const sharedTarget = (batch: Batch, key: string) => `batch\n${batch}\n${key}`;

/** The form a section has now: as edited, carried over to a plugin's new fields, else at its defaults. */
function formOf(stored: FormState | undefined, section: Section): FormState {
  if (stored === undefined) {
    return startForm(section.fields);
  }
  return stored.fields === section.fields ? stored : carryOver(stored, section.fields);
}

const loadedOf = (options: ReadonlyMap<string, OptionsState>) => new Map([...options].flatMap(([id, state]) => (state.kind === "loaded" ? [[id, state.choices] as const] : [])));

/** A view's checks, made once for each view: a view is made again only when its own form, options, or row change. */
const checked = new WeakMap<SectionView, { isShownInvalid: boolean; isInvalid: boolean }>();

function checksOf(view: SectionView) {
  const found = checked.get(view);
  if (found !== undefined) {
    return found;
  }
  const loaded = loadedOf(view.view.options);
  const checks = { isShownInvalid: shownProblems(view.view.form, loaded).size > 0, isInvalid: problemsOf(view.view.form, loaded).size > 0 };
  checked.set(view, checks);
  return checks;
}

function blockerOf(views: readonly SectionView[]): PluginBlocker | undefined {
  const refused = views.find((each) => each.refusal !== undefined || each.view.form.refusals.size > 0);
  if (refused !== undefined) {
    return { text: "Options refused", plugin: refused.section.pluginName };
  }
  const invalid = views.find((each) => checksOf(each).isShownInvalid);
  return invalid === undefined ? undefined : { text: "Options not valid", plugin: invalid.section.pluginName };
}

const hasProblems = (views: readonly SectionView[]) => views.some((each) => checksOf(each).isInvalid);

/** The forms behind the sections, kept by target until their row leaves the list, which only a change of the list's order looks for. */
function createForms(order: () => readonly string[], forget: (kept: (input: string) => boolean) => void) {
  const [forms, setForms] = createSignal<ReadonlyMap<string, FormState>>(new Map());
  const [isAttempted, setAttempted] = createSignal(false);
  createEffect(
    on(order, (listed) => {
      const inputs = new Set(listed);
      forget((input) => inputs.has(input));
      const gone = new Set([...untrack(forms).keys()].filter((target) => target.startsWith("row\n") && !inputs.has(target.split("\n")[1] ?? "")));
      if (gone.size > 0) {
        setForms((all) => new Map([...all].filter(([target]) => !gone.has(target))));
      }
    }),
  );
  const put = (target: string, form: FormState) => setForms((all) => new Map([...all, [target, form]]));
  return { forms, put, isAttempted, attempt: () => setAttempted(true) };
}

/** A row's facts for its predicates, made again only when the row or the queue change. */
function createFacts(queue: () => string | undefined) {
  const made = new WeakMap<Entry, { queue: string | undefined; facts: JobFacts }>();
  return (entry: Entry): JobFacts => {
    const now = queue();
    const found = made.get(entry);
    if (found !== undefined && found.queue === now) {
      return found.facts;
    }
    const probe = probeOf(entry);
    const facts = rowFacts({ input: entry.input, name: typedName(entry), suggestedName: probe?.suggestedName, mime: probe?.mime, size: probe?.size, queue: now });
    made.set(entry, { queue: now, facts });
    return facts;
  };
}

/** The views of the sections: each row's own, and each call's shared ones. */
function createViews(deps: AddPluginsDeps) {
  const rows = createRowPlugins({ plugins: deps.plugins, stepsOf: (input) => plan.stepsOf(input) });
  const plan = createPlan({ gateway: deps.plugins.gateway, scheduler: deps.plugins.scheduler, rows: deps.rows, queue: deps.queue, isWanted: rows.hasPlugins });
  const cache = createTargetCache<SectionView>();
  const store = createForms(deps.rows.order, (isKept) => {
    rows.forget(isKept);
    cache.forget((target) => !target.startsWith("row\n") || isKept(target.split("\n")[1] ?? ""));
  });
  const refusals = createRefusals({ plan, reprobe: deps.reprobe });
  const ids = new Map<string, number>();
  const idOf = (target: string) => ids.get(target) ?? (ids.set(target, ids.size).get(target) as number);
  const viewOf = (target: string, section: Section, job: JobFacts | undefined) => {
    const form = { ...formOf(store.forms().get(target), section), ...(store.isAttempted() ? { isSubmitted: true } : {}), ...(job === undefined ? {} : { job }) };
    const view: FormView = { form, options: options.of(target), pending: { kind: "none" }, availability: "open" };
    return { section, target, idPrefix: `add-plugin-${idOf(target)}`, view };
  };
  /** The view made from these, kept while they and the target's form, options, and Download's press stay the same. */
  const cached = <T extends SectionView>(target: string, from: readonly unknown[], make: () => T): T =>
    cache.get(target, [store.forms().get(target), options.of(target), store.isAttempted(), ...from], make) as T;
  const factsOf = createFacts(deps.queue);
  const ownViews = (entry: Entry): SectionView[] =>
    rows.of(entry).sections.filter((section) => !section.isShared).map((section) => {
      const target = rowTarget(entry.input, section.key);
      const [job, label, refusal] = [factsOf(entry), rowLabel(section, entry), refusals.wholeFor(target, probeOf(entry))];
      return cached(target, [section, job, label, refusal], () => ({ ...viewOf(target, section, job), label, ...(refusal === undefined ? {} : { refusal }) }));
    });
  const shared = createSharedIndex(deps.rows, rows.hasPlugins, (entry) => rows.of(entry).sections.filter((section) => section.isShared));
  const sharedViews = createMemo((): SharedView[] =>
    shared().map((each) => {
      const target = sharedTarget(each.batch, each.section.key);
      const [label, refusal] = [sharedLabel(each), refusals.wholeFor(target, undefined)];
      return cached(target, [each.section, each.rows, each.isLater, label, refusal], () => ({ ...viewOf(target, each.section, undefined), ...each, label, ...(refusal === undefined ? {} : { refusal }) }));
    }),
  );
  const options = createSectionOptions(deps.plugins, () => drawn(deps.shown(), ownViews, sharedViews()));
  return { rows, store, refusals, ownViews, sharedViews, options };
}

/** The sections whose option sources are asked: the shown row's own, and the shared ones. */
function drawn(entry: Entry | undefined, ownViews: (entry: Entry) => SectionView[], shared: readonly SharedView[]): Asked[] {
  const own = entry === undefined ? [] : ownViews(entry).map((each) => ({ target: each.target, section: each.section, form: each.view.form, row: optionRow(each.section, entry) }));
  return [...own, ...shared.map((each) => ({ target: each.target, section: each.section, form: each.view.form }))];
}

const sentOf = (views: readonly SectionView[]) => views.map((each) => ({ section: each.section, values: addValues(each.view.form) }));

export function createAddPlugins(deps: AddPluginsDeps): AddPlugins {
  const views = createViews(deps);
  const waiting = createWaiting({ scheduler: deps.plugins.scheduler, loading: (entry) => views.rows.of(entry).loading });
  const shownViews = () => [...(deps.shown() === undefined ? [] : views.ownViews(deps.shown() as Entry)), ...views.sharedViews()];
  return {
    rowSections: views.ownViews,
    notes: (entry) => ({ off: views.rows.of(entry).off, undescribed: views.rows.of(entry).undescribed, stalled: waiting.stalledFor(entry) }),
    shared: views.sharedViews,
    edit: (target, fieldId, value) => {
      const view = shownViews().find((each) => each.target === target);
      if (view !== undefined) {
        views.store.put(target, editForm(formOf(views.store.forms().get(target), view.section), fieldId, value));
      }
    },
    retryOptions: (target, fieldId) => views.options.retry(target, fieldId),
    fieldsOf: (entry) => entryPluginFields(sentOf(views.ownViews(entry)), views.rows.hasPlugins() ? plannedFacts(entry) : {}),
    callFields: (batch) => {
      const stepOptions: ExtensionValues = valuesByExtension(sentOf(views.sharedViews().filter((each) => each.batch === batch)));
      return Object.keys(stepOptions).length === 0 ? {} : { stepOptions };
    },
    blocker: (entry) => (toAdd([entry]).length > 0 ? blockerOf(views.ownViews(entry)) : undefined),
    blocksShared: () => blockerOf(views.sharedViews()) !== undefined,
    prepare: async (added) => {
      const isReady = await waiting.until(added);
      views.store.attempt();
      return isReady && !hasProblems([...added.flatMap(views.ownViews), ...views.sharedViews()]);
    },
    refuse: (error) => views.refusals.refuse(error, { ownViews: views.ownViews, sharedViews: views.sharedViews, put: views.store.put }),
  };
}

export interface AddPlugins {
  rowSections: (entry: Entry) => SectionView[];
  notes: (entry: Entry) => RowNotes;
  shared: () => SharedView[];
  edit: (target: string, fieldId: string, value: FieldValue) => void;
  retryOptions: (target: string, fieldId: string) => void;
  /** What the row's `job.add` entry carries. */
  fieldsOf: (entry: Entry) => AddEntryPluginFields;
  /** What one call's options carry: the values of the steps its batch shares. */
  callFields: (batch: Batch) => { stepOptions?: ExtensionValues };
  blocker: (entry: Entry) => PluginBlocker | undefined;
  blocksShared: () => boolean;
  /** Before an add: waits for descriptions still coming, then shows every problem; whether to go on. */
  prepare: (added: readonly Entry[]) => Promise<boolean>;
  /** Puts a refusal of plugin values where it belongs; false for any other refusal. */
  refuse: (error: unknown) => boolean;
}

/** No plugins: the dialog is as it is without them. */
export const NO_PLUGINS: AddPlugins = {
  rowSections: () => [],
  notes: () => ({ off: [], undescribed: [], stalled: [] }),
  shared: () => [],
  edit: () => undefined,
  retryOptions: () => undefined,
  fieldsOf: () => ({}),
  callFields: () => ({}),
  blocker: () => undefined,
  blocksShared: () => false,
  prepare: async () => true,
  refuse: () => false,
};
