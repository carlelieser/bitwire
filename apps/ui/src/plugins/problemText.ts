// The words under a plugin field whose value fails its check (FEATURES §5
// "Plugins"). The engine's refusal of a value is shown in its own words.

import { type FormState, shownFields, shownProblems } from "./form";
import type { OptionsState } from "./options";
import type { Field } from "./schema";
import type { FieldProblem } from "./validate";

const CHOSEN: ReadonlySet<string> = new Set(["select", "multiselect"]);

function required(field: Field): string {
  if (CHOSEN.has(field.type)) {
    return "Choose an option.";
  }
  return field.type === "path" ? "Choose a folder." : "Enter a value.";
}

const schemes = (names: readonly string[]) => new Intl.ListFormat("en", { type: "disjunction" }).format(names.map((name) => `${name}://`));
const number = (value: number) => value.toLocaleString("en");

/** The message for a problem the client found in a field's value. */
export function problemText(problem: FieldProblem, field: Field): string {
  switch (problem.kind) {
    case "required":
      return required(field);
    case "pattern":
      return "This isn't in the form the plugin expects.";
    case "tooShort":
      return `Use at least ${number(problem.min)} characters.`;
    case "tooLong":
      return `Use at most ${number(problem.max)} characters.`;
    case "notANumber":
      return "Enter a number.";
    case "belowMin":
      return `Enter ${number(problem.min)} or more.`;
    case "aboveMax":
      return `Enter ${number(problem.max)} or less.`;
    case "notAStep":
      return `Enter a value in steps of ${number(problem.step)}.`;
    case "notAChoice":
      return "Choose one of the options.";
    case "tooMany":
      return `Use at most ${number(problem.max)} entries.`;
    case "itemPattern":
      return `Entry ${problem.index + 1} isn't in the form the plugin expects.`;
    case "keyPattern":
      return `Key ${problem.index + 1} is empty or isn't in the form the plugin expects.`;
    case "duplicateKey":
      return `Key ${problem.index + 1} is used twice.`;
    case "itemTooLong":
      return `Entry ${problem.index + 1} is longer than ${number(problem.max)} characters.`;
    case "keyTooLong":
      return `Key ${problem.index + 1} is longer than ${number(problem.max)} characters.`;
    case "valueTooLong":
      return `The value of key ${problem.index + 1} is longer than ${number(problem.max)} characters.`;
    case "tooMuchWork":
      return `Checking these entries against the plugin's pattern takes more than ${number(problem.steps)} steps, the most Bitwire spends on one field. Use fewer or shorter entries.`;
    case "notAUrl":
      return "Enter a full address, such as https://example.com.";
    case "scheme":
      return `Use an address that starts with ${schemes(problem.schemes)}.`;
    case "userInfo":
      return "Take the user name and password out of the address. Enter them in the plugin's password or token field instead.";
    case "portRequired":
      return "Add the port to the address, such as example.com:7000.";
    case "portZero":
      return "Use a port from 1 to 65,535.";
  }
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
