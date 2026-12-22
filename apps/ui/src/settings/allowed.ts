// The window's words for a setting the engine refused by what it allows
// (`data.allowed`), never from the engine's message.

import { engineData } from "../engine/errors";
import type { AllowedValues } from "../engine/rpc.gen";
import { inWords } from "./durations";

const IEC_UNITS = ["B", "KiB", "MiB", "GiB", "TiB"];

/** "256 KiB": a size in the largest binary unit that holds it whole. */
function sizeInWords(bytes: number): string {
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && value % 1024 === 0 && unit < IEC_UNITS.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value} ${IEC_UNITS[unit]}`;
}

export function allowedProblem(allowed: AllowedValues): string {
  switch (allowed.name) {
    case "oneOf":
      return `Choose one of ${allowed.values.join(", ")}.`;
    case "wholeNumber":
      return `Enter a whole number from ${allowed.min} to ${allowed.max}.`;
    case "size":
      return `Enter a size from ${sizeInWords(allowed.min)} to ${sizeInWords(allowed.max)}.`;
    case "duration":
      return `Enter a time from ${inWords(allowed.min)} to ${inWords(allowed.max)}.`;
  }
}

/** The wording for a value outside what its setting allows; `undefined` when `error` is no such refusal. */
export function allowedRefusal(error: unknown): string | undefined {
  const data = engineData(error);
  if (data?.kind !== "invalid_input" || data.allowed === undefined) {
    return undefined;
  }
  return allowedProblem(data.allowed);
}
