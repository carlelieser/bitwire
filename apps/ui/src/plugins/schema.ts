// A plugin's ui-schema v1 document (PLUGINS §7) as the client holds it once
// it has been checked: every text bounded, every predicate parsed.

import type { Matcher } from "./patternMatch";
import type { Predicate } from "./predicate";

export interface Choice {
  value: string;
  label: string;
}

/** Fixed choices, or an option source the client asks `plugin.options` for. */
export type ChoiceSource = { kind: "fixed"; choices: Choice[] } | { kind: "source"; name: string };

/** A pattern in the subset both sides run in linear time (PLUGINS §7.5). */
export interface Pattern {
  source: string;
  matcher: Matcher;
}

interface FieldBase {
  id: string;
  label: string;
  description?: string;
  group?: string;
  isRequired: boolean;
  placeholder?: string;
  visibleWhen?: Predicate;
}

export type StringField = FieldBase & { type: "string"; default?: string; pattern?: Pattern; minLength?: number; maxLength: number };
export type TextField = FieldBase & { type: "text"; default?: string; maxLength: number };
export type NumberField = FieldBase & { type: "number"; default?: number; min?: number; max?: number; step?: number };
export type BoolField = FieldBase & { type: "bool"; default?: boolean };
export type SelectField = FieldBase & { type: "select"; default?: string; options: ChoiceSource };
export type MultiselectField = FieldBase & { type: "multiselect"; default?: string[]; options: ChoiceSource };
export type ListField = FieldBase & { type: "list"; default?: string[]; pattern?: Pattern; maxItems: number };
export type MapField = FieldBase & { type: "map"; default?: Record<string, string>; keyPattern?: Pattern; maxItems: number };
export type SecretField = FieldBase & { type: "secret"; credentialKey?: string };
export type UrlField = FieldBase & { type: "url"; default?: string; schemes: string[]; grant?: "network" | "sockets" };
export type PathField = FieldBase & { type: "path"; default?: string };
export type ButtonField = FieldBase & { type: "button"; action: string };
export type InfoField = FieldBase & { type: "info" };

export type Field =
  | StringField
  | TextField
  | NumberField
  | BoolField
  | SelectField
  | MultiselectField
  | ListField
  | MapField
  | SecretField
  | UrlField
  | PathField
  | ButtonField
  | InfoField;

export type FieldType = Field["type"];

/** A map's entries as the form edits them, in order: a key may be empty or repeated until it is fixed. */
export type MapRows = [key: string, value: string][];

/** What a form holds for a field; `button` and `info` hold nothing. */
export type FieldValue = string | number | boolean | string[] | Record<string, string> | MapRows | undefined;

/** A form's values by field id; ids are the plugin's to choose, so they key a `Map`. */
export type FormValues = ReadonlyMap<string, FieldValue>;

export interface Group {
  id: string;
  label: string;
  description?: string;
}

export type Format = "text" | "bytes" | "number" | "datetime" | "duration" | "url";

export interface Column {
  id: string;
  label: string;
  metaKey: string;
  align: "start" | "end";
  format: Format;
}

export interface PanelRow {
  label: string;
  metaKey: string;
  format: Format;
}

export interface JobPanel {
  id: string;
  label: string;
  when?: Predicate;
  rows: PanelRow[];
}

export interface ContextAction {
  id: string;
  label: string;
  when?: Predicate;
}

export interface GlobalAction {
  id: string;
  label: string;
  placement: "palette" | "tray";
}

/** `addDialog[]` and `stepOptions[]`: fields for one extension. */
export interface ExtensionFields {
  extension: string;
  fields: Field[];
}

export interface Description {
  groups: Group[];
  settings: Field[];
  columns: Column[];
  jobPanels: JobPanel[];
  contextActions: ContextAction[];
  globalActions: GlobalAction[];
  addDialog: ExtensionFields[];
  stepOptions: ExtensionFields[];
  signInAction?: string;
}

/** `show-form` and `needs-input` (PLUGINS §7.4). */
export interface FormDocument {
  title: string;
  message?: string;
  fields: Field[];
  submit: string;
}

export const EMPTY_DESCRIPTION: Description = { groups: [], settings: [], columns: [], jobPanels: [], contextActions: [], globalActions: [], addDialog: [], stepOptions: [] };
