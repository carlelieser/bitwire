// The client reads ui-schema documents, `when` predicates, field values,
// patterns, action effects, the hosts a url field grants, the links a
// plugin may open, and a url setting in a predicate as the cases shared with
// the engine and the desktop shell say (api/plugin-ui-cases.json), so they
// cannot drift.

import { describe, expect, it } from "vitest";

import sharedCases from "../../../../api/plugin-ui-cases.json";
import { checkDescription, checkForm } from "./decode";
import { fieldOf } from "./decodeFields";
import { type Effect, effectsOf, isOpenable } from "./effects";
import { type GrantedAddress, newPlaces, type Place } from "./grants";
import { holds, isShownFor, type JobFacts, type PredicateScope, type PredicateSettings } from "./evaluate";
import { compilePattern, matches } from "./patternMatch";
import { parsePredicate } from "./predicate";
import { placeOf } from "./signIns";
import type { Description, FieldValue } from "./schema";
import { predicateSettings, startForm } from "./form";
import { contributors } from "./surfaces";
import type { PluginEntry } from "./contributions";
import { checkValue } from "./validate";
import type { CapabilityView, PluginView } from "./wire";

/** A job as the cases write it: keys named as predicates read them (`job.paused_reason`, `job.tag.<name>`). */
type CaseJob = Omit<JobFacts, "pausedReason" | "tags"> & { paused_reason?: string; tag: Record<string, boolean> };

interface CaseContext {
  job?: CaseJob;
  selection?: { count: number };
  settings?: PredicateSettings;
}

interface PredicateCase {
  about: string;
  when: string;
  context: CaseContext;
  holds: boolean;
}

interface ActionCase {
  about: string;
  when?: string;
  jobs: CaseJob[];
  settings?: PredicateSettings;
  shown: boolean;
}

interface ValidationCase {
  about: string;
  field: unknown;
  value?: FieldValue;
  problem: unknown;
}

interface PatternCase {
  pattern: string;
  /** The field's longest text; 4,096 when not given. */
  maxLength?: number;
  text?: string;
  matches?: boolean;
  isRefused?: boolean;
}

interface DocumentCase {
  about: string;
  document: unknown;
  isValid: boolean;
  settings?: string[];
  columns?: { id: string; align: string; format: string }[];
  globalActions?: string[];
}

interface FormCase {
  about: string;
  form: unknown;
  isValid: boolean;
}

interface EffectCase {
  about: string;
  effects: unknown[];
  applied: unknown[];
}

interface LinkCase {
  about: string;
  url: string;
  opens: boolean;
  /** Where the confirmation says it goes. */
  place?: string;
}

interface GrantCase {
  about: string;
  capabilities: { name: CapabilityView["name"]; scope: CapabilityView["scope"]; state: CapabilityView["state"] }[];
  fields: GrantedAddress[];
  asked: Place[];
}

/** A url setting as the engine saved it, and as `plugin.getSettings` returns it below `admin` scope and at it. */
interface SettingsReadCase {
  about: string;
  field: unknown;
  saved: string;
  read: string;
  admin: string;
  /** The engine took a user name or password out, at both scopes, and names the field. */
  isUserInfoRemoved?: boolean;
}

const cases = sharedCases as unknown as {
  predicates: PredicateCase[];
  actions: ActionCase[];
  validations: ValidationCase[];
  patterns: PatternCase[];
  documents: DocumentCase[];
  forms: FormCase[];
  effects: EffectCase[];
  grants: GrantCase[];
  links: LinkCase[];
  settingsReads: SettingsReadCase[];
};

/** What `settings.f` reads, in a form and in the main window, given the value a client of either scope was sent. */
function settingRead(raw: unknown, sent: string): unknown[] {
  const field = fieldOf(raw, "field");
  if (field === undefined) {
    throw new Error(`the case's field ${JSON.stringify(raw)} was refused`);
  }
  const description: Description = { groups: [], settings: [field], contextActions: [], globalActions: [], columns: [], jobPanels: [], addDialog: [], stepOptions: [] };
  const plugin: PluginView = { id: "p", name: "P", version: "1", description: "", status: "enabled", isSideloaded: false, hasUi: true, capabilities: [] };
  const entry: PluginEntry = { plugin, description, settings: { f: sent } };
  return [predicateSettings(startForm([field], { f: sent }))["f"], contributors([entry])[0]?.settings["f"]];
}

function factsOf(job: CaseJob): JobFacts {
  const { paused_reason: pausedReason, tag, ...rest } = job;
  const tags = Object.keys(tag).filter((name) => tag[name] === true);
  return { ...rest, tags, ...(pausedReason === undefined ? {} : { pausedReason }) };
}

function scopeOf(context: CaseContext): PredicateScope {
  return {
    ...(context.job === undefined ? {} : { job: factsOf(context.job) }),
    ...(context.selection === undefined ? {} : { selectionCount: context.selection.count }),
    ...(context.settings === undefined ? {} : { settings: context.settings }),
  };
}

/** A form's fields are compared by id, as the cases name them. */
function comparable(effect: Effect): unknown {
  return effect.kind === "showForm" ? { kind: "showForm", title: effect.form.title, fields: effect.form.fields.map((field) => field.id) } : effect;
}

describe("shared plugin UI cases", () => {
  it.each(cases.predicates)("predicate: $about ($when)", (entry) => {
    expect(holds(parsePredicate(entry.when), scopeOf(entry.context))).toBe(entry.holds);
  });

  it.each(cases.actions)("action: $about", (entry) => {
    const predicate = entry.when === undefined ? undefined : parsePredicate(entry.when);
    expect(isShownFor(predicate, entry.jobs.map(factsOf), entry.settings)).toBe(entry.shown);
  });

  it.each(cases.validations)("field: $about", (entry) => {
    const field = fieldOf(entry.field, "field");
    expect(field).toBeDefined();
    if (field !== undefined) {
      const choices = "options" in field && field.options.kind === "fixed" ? field.options.choices : undefined;
      expect(checkValue(field, entry.value, choices) ?? null).toEqual(entry.problem);
    }
  });

  it.each(cases.patterns)("pattern: $pattern", (entry) => {
    const matcher = compilePattern(entry.pattern, entry.maxLength);
    if (entry.isRefused === true) {
      expect(matcher).toBeUndefined();
    } else {
      expect(matcher && matches(matcher, entry.text ?? "")).toBe(entry.matches);
    }
  });

  it.each(cases.documents)("document: $about", (entry) => {
    const checked = checkDescription(entry.document);
    expect(checked.isValid).toBe(entry.isValid);
    if (checked.isValid) {
      expect(checked.value.settings.map((field) => field.id)).toEqual(entry.settings);
      const columns = checked.value.columns.map(({ id, align, format }) => ({ id, align, format }));
      expect(entry.columns ?? columns).toEqual(columns);
      expect(entry.globalActions ?? []).toEqual(entry.globalActions === undefined ? [] : checked.value.globalActions.map((action) => action.id));
    }
  });

  it.each(cases.forms)("form: $about", (entry) => {
    expect(checkForm(entry.form).isValid).toBe(entry.isValid);
  });

  it.each(cases.effects)("effects: $about", (entry) => {
    expect(effectsOf(entry.effects).map(comparable)).toEqual(entry.applied);
  });

  it.each(cases.grants)("grant: $about", (entry) => {
    const capabilities = entry.capabilities.map((capability): CapabilityView => ({ ...capability, risk: "medium", isOptional: false }));
    expect(newPlaces(entry.fields, capabilities)).toEqual(entry.asked);
  });

  it.each(cases.settingsReads)("url setting in a predicate: $about", (entry) => {
    expect([...settingRead(entry.field, entry.admin), ...settingRead(entry.field, entry.read)]).toEqual([entry.read, entry.read, entry.read, entry.read]);
  });

  it.each(cases.links)("link: $about", (entry) => {
    expect(isOpenable(entry.url)).toBe(entry.opens);
    if (entry.opens) {
      expect(placeOf(entry.url)).toBe(entry.place);
    }
  });
});
