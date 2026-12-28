// Worded from `data.allowed`, never from the engine's message.

import { engineData } from "../engine/errors";
import type { AllowedValues } from "../engine/rpc.gen";
import { inWords } from "./durations";
import { message } from "../i18n";

const IEC_UNITS = ["B", "KiB", "MiB", "GiB", "TiB"];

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
      return message("settings-choose-one-of", { values: allowed.values.join(", ") });
    case "wholeNumber":
      return message("settings-whole-number-range-allowed", { min: allowed.min, max: allowed.max });
    case "size":
      return message("settings-size-range", { min: sizeInWords(allowed.min), max: sizeInWords(allowed.max) });
    case "duration":
      return message("settings-time-range", { min: inWords(allowed.min), max: inWords(allowed.max) });
  }
}

export function allowedRefusal(error: unknown): string | undefined {
  const data = engineData(error);
  if (data?.kind !== "invalid_input" || data.allowed === undefined) {
    return undefined;
  }
  return allowedProblem(data.allowed);
}
