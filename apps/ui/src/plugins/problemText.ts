// The engine's refusal of a value is shown in its own words.

import { type FormState, isAsSaved, shownFields, shownProblems } from "./form";
import type { OptionsState } from "./options";
import type { Field } from "./schema";
import type { FieldProblem } from "./validate";
import { message } from "../i18n";

const CHOSEN: ReadonlySet<string> = new Set(["select", "multiselect"]);

function required(field: Field): string {
  if (CHOSEN.has(field.type)) {
    return message("plugins-required-select");
  }
  return field.type === "path" ? message("plugins-required-folder") : message("plugins-required-value");
}

const schemes = (names: readonly string[]) => new Intl.ListFormat("en", { type: "disjunction" }).format(names.map((name) => `${name}://`));
const number = (value: number) => value.toLocaleString("en");

/** The message for a problem the client found in a field's value. */
export function problemText(problem: FieldProblem, field: Field): string {
  switch (problem.kind) {
    case "required":
      return required(field);
    case "wrongType":
      return message("plugins-wrong-kind");
    case "pattern":
      return message("plugins-wrong-form");
    case "tooShort":
      return message("plugins-too-short", { min: number(problem.min) });
    case "tooLong":
      return message("plugins-too-long", { max: number(problem.max) });
    case "notANumber":
      return message("plugins-not-a-number");
    case "belowMin":
      return message("plugins-too-small", { min: number(problem.min) });
    case "aboveMax":
      return message("plugins-too-large", { max: number(problem.max) });
    case "notAStep":
      return message("plugins-step", { step: number(problem.step) });
    case "notAChoice":
      return message("plugins-not-an-option");
    case "tooMany":
      return message("plugins-too-many-entries", { max: number(problem.max) });
    case "itemPattern":
      return message("plugins-entry-form", { index: problem.index + 1 });
    case "keyPattern":
      return message("plugins-key-empty", { index: problem.index + 1 });
    case "duplicateKey":
      return message("plugins-key-duplicate", { index: problem.index + 1 });
    case "itemTooLong":
      return message("plugins-entry-too-long", { index: problem.index + 1, max: number(problem.max) });
    case "keyTooLong":
      return message("plugins-key-too-long", { index: problem.index + 1, max: number(problem.max) });
    case "valueTooLong":
      return message("plugins-value-too-long", { index: problem.index + 1, max: number(problem.max) });
    case "tooMuchWork":
      return message("plugins-pattern-too-many-steps", { steps: number(problem.steps) });
    case "notAUrl":
      return message("plugins-not-a-url");
    case "scheme":
      return message("plugins-wrong-scheme", { schemes: schemes(problem.schemes) });
    case "userInfo":
      return message("plugins-user-info");
    case "portRequired":
      return message("plugins-port-missing");
    case "portZero":
      return message("plugins-port-zero");
  }
}



/** A note under a field that is no problem: a saved address the engine cleaned, until the field is edited. */
export function fieldNotes(form: FormState): Map<string, string> {
  return new Map(shownFields(form).flatMap((field) => (form.userInfoRemoved.has(field.id) && isAsSaved(form, field.id) ? [[field.id, message("plugins-user-info-removed")] as const] : [])));
}

/** What shows under each shown field, by field id: the engine's refusal first, else the client's own problem. */
export function fieldMessages(form: FormState, options: ReadonlyMap<string, OptionsState>): Map<string, string> {
  const loaded = new Map([...options].flatMap(([id, state]) => (state.kind === "loaded" ? [[id, state.choices] as const] : [])));
  const problems = shownProblems(form, loaded);
  return new Map(
    shownFields(form).flatMap((field) => {
      const problem = problems.get(field.id);
      const text = form.refusals.get(field.id) ?? (problem === undefined ? undefined : problemText(problem, field));
      return text === undefined ? [] : [[field.id, text] as const];
    }),
  );
}
