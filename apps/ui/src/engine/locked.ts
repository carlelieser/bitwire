// The words for a setting a variable, a flag, or the managed policy fixes,
// from its layer alone (FEATURES §5 "Engine errors"): the same whether the
// Settings window shows it under the row or a limit control shows a refused
// change, and never the engine's message.

import { engineData } from "./errors";
import type { SettingLayer } from "./rpc.gen";

/** The variable that sets `key`: `BITWIRE_` and the key in capitals with `_` for `.`. */
export function variableOf(key: string): string {
  return `BITWIRE_${key.toUpperCase().replaceAll(".", "_")}`;
}

/** Why a value `layer` holds cannot be changed, in words; `undefined` for a layer that does not fix it. `variable` names the variable of the environment layer. */
export function lockedNote(layer: SettingLayer, variable: string | undefined): string | undefined {
  switch (layer) {
    case "environment":
      return `Set by the ${variable} variable.`;
    case "flag":
      return "Set by the --set flag the engine started with.";
    case "policy":
      return "Set by your organization's policy.";
    default:
      return undefined;
  }
}

/** The words for a refused change of a setting that is locked, from the refusal's `data.locked`; `undefined` when `error` is no such refusal. */
export function lockedRefusal(error: unknown): string | undefined {
  const locked = engineData(error)?.locked;
  return locked === undefined ? undefined : lockedNote(locked.layer, variableOf(locked.key));
}
