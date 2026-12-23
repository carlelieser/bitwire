// A plugin's ui-schema v1 document and form documents (PLUGINS §7), checked
// before anything is drawn. One that fails is refused whole: the plugin's UI
// contribution is off, and nothing else of the app changes (PLUGINS §7.2).

import { fieldsAt } from "./decodeFields";
import { depthOf, isNumber, JsonReader, Malformed, UNKNOWN_CHOICE } from "./json";
import type { Column, ContextAction, Description, ExtensionFields, Field, Format, FormDocument, GlobalAction, Group, JobPanel, PanelRow } from "./schema";

export const DOCUMENT_BOUNDS = {
  /** PLUGINS §3.2: a document's JSON text, in bytes. */
  bytes: 64 * 1024,
  /** How deep objects and lists may nest. */
  depth: 8,
  groups: 32,
  columns: 16,
  panels: 16,
  panelRows: 32,
  actions: 32,
  extensions: 16,
} as const;

export type Checked<T> = { isValid: true; value: T } | { isValid: false; problem: string };

const FORMATS: readonly Format[] = ["text", "bytes", "number", "datetime", "duration", "url"];
const ALIGNS: readonly Column["align"][] = ["start", "end"];
const PLACEMENTS: readonly GlobalAction["placement"][] = ["palette", "tray"];

const groupOf = (entry: unknown, path: string): Group => {
  const read = new JsonReader(entry, path);
  const description = read.optionalText("description", "prose");
  return { id: read.id("id"), label: read.text("label", "label"), ...(description === undefined ? {} : { description }) };
};

const columnOf = (entry: unknown, path: string): Column => {
  const read = new JsonReader(entry, path);
  return { id: read.id("id"), label: read.text("label", "label"), metaKey: read.id("metaKey"), align: read.choiceOr("align", ALIGNS, "start"), format: read.choiceOr("format", FORMATS, "text") };
};

const panelRowOf = (entry: unknown, path: string): PanelRow => {
  const read = new JsonReader(entry, path);
  return { label: read.text("label", "label"), metaKey: read.id("metaKey"), format: read.choiceOr("format", FORMATS, "text") };
};

const panelOf = (entry: unknown, path: string): JobPanel => {
  const read = new JsonReader(entry, path);
  const when = read.predicate("when");
  const rows = read.list("fields", { max: DOCUMENT_BOUNDS.panelRows, read: panelRowOf });
  return { id: read.id("id"), label: read.text("label", "label"), rows, ...(when === undefined ? {} : { when }) };
};

const contextActionOf = (entry: unknown, path: string): ContextAction => {
  const read = new JsonReader(entry, path);
  const when = read.predicate("when");
  return { id: read.id("id"), label: read.text("label", "label"), ...(when === undefined ? {} : { when }) };
};

/** An action placed where this client does not know is left out, as it has nowhere to go. */
const globalActionOf = (entry: unknown, path: string): GlobalAction | undefined => {
  const read = new JsonReader(entry, path);
  const placement = read.choice("placement", PLACEMENTS);
  const action = { id: read.id("id"), label: read.text("label", "label") };
  return placement === UNKNOWN_CHOICE ? undefined : { ...action, placement: placement ?? "palette" };
};

/** Add-dialog and step fields send their values to the plugin before any job exists, so none holds a secret, changes a grant, or acts (PLUGINS §7.5). */
const NEVER_BEFORE_ADD: ReadonlySet<string> = new Set(["secret", "path", "button"]);
const isGranting = (field: Field) => field.type === "url" && field.grant !== undefined;
const isRefusedBeforeAdd = (field: Field) => NEVER_BEFORE_ADD.has(field.type) || isGranting(field);

const extensionOf = (entry: unknown, path: string): ExtensionFields => {
  const read = new JsonReader(entry, path);
  const fields = fieldsAt(read, "fields");
  const refused = fields.findIndex(isRefusedBeforeAdd);
  if (refused >= 0) {
    throw new Malformed(`${read.path}.fields[${refused}].type`);
  }
  return { extension: read.id("extension"), fields };
};

/** Two entries of one list with one id are refused: actions and columns are found by id. */
function unique<T extends { id: string }>(entries: T[], path: string): T[] {
  if (new Set(entries.map((entry) => entry.id)).size !== entries.length) {
    throw new Malformed(path);
  }
  return entries;
}

function descriptionOf(read: JsonReader): Description {
  if (read.optional("version", isNumber) !== 1) {
    throw new Malformed(`${read.path}.version`);
  }
  const signInAction = read.optionalId("signInAction");
  return {
    groups: unique(read.list("groups", { max: DOCUMENT_BOUNDS.groups, read: groupOf }), "groups"),
    settings: fieldsAt(read, "settings"),
    columns: unique(read.list("columns", { max: DOCUMENT_BOUNDS.columns, read: columnOf }), "columns"),
    jobPanels: unique(read.list("jobPanels", { max: DOCUMENT_BOUNDS.panels, read: panelOf }), "jobPanels"),
    contextActions: unique(read.list("contextActions", { max: DOCUMENT_BOUNDS.actions, read: contextActionOf }), "contextActions"),
    globalActions: unique(read.list("globalActions", { max: DOCUMENT_BOUNDS.actions, read: globalActionOf }), "globalActions"),
    addDialog: read.list("addDialog", { max: DOCUMENT_BOUNDS.extensions, read: extensionOf }),
    stepOptions: read.list("stepOptions", { max: DOCUMENT_BOUNDS.extensions, read: extensionOf }),
    ...(signInAction === undefined ? {} : { signInAction }),
  };
}

/** A form's values reach the plugin, so it may hold no `secret` field (PLUGINS §7.5). */
function formOf(read: JsonReader): FormDocument {
  const message = read.optionalText("message", "prose");
  const fields = fieldsAt(read, "fields");
  const secret = fields.findIndex((field) => field.type === "secret");
  if (secret >= 0) {
    throw new Malformed(`${read.path}.fields[${secret}].type`);
  }
  return { title: read.text("title", "label"), fields, submit: read.text("submit", "label"), ...(message === undefined ? {} : { message }) };
}

/** The size bound, checked before anything is read: a document past it is never walked. */
function sizeProblem(raw: unknown): string | undefined {
  if (depthOf(raw, DOCUMENT_BOUNDS.depth) > DOCUMENT_BOUNDS.depth) {
    return "The document nests too deep.";
  }
  const bytes = new TextEncoder().encode(JSON.stringify(raw) ?? "").length;
  return bytes > DOCUMENT_BOUNDS.bytes ? "The document is larger than 64 KiB." : undefined;
}

function checked<T>(raw: unknown, read: (reader: JsonReader) => T): Checked<T> {
  const problem = sizeProblem(raw);
  if (problem !== undefined) {
    return { isValid: false, problem };
  }
  try {
    return { isValid: true, value: read(new JsonReader(raw, "document")) };
  } catch (error: unknown) {
    if (error instanceof Malformed) {
      return { isValid: false, problem: error.message };
    }
    throw error;
  }
}

/** A `ui.describe` document as `plugin.ui` sent it. */
export function checkDescription(raw: unknown): Checked<Description> {
  return checked(raw, descriptionOf);
}

/** A `show-form` or `needs-input` form document. */
export function checkForm(raw: unknown): Checked<FormDocument> {
  return checked(raw, formOf);
}
