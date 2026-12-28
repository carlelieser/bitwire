// Worded from the layer alone, never from the engine's message (FEATURES §5 "Engine errors").

import { message } from "../i18n";
import { engineData } from "./errors";
import type { SettingLayer } from "./rpc.gen";

export function variableOf(key: string): string {
  return `BITWIRE_${key.toUpperCase().replaceAll(".", "_")}`;
}

export function lockedNote(layer: SettingLayer, variable: string | undefined): string | undefined {
  switch (layer) {
    case "environment":
      return message("engine-locked-environment", { variable: variable ?? "" });
    case "flag":
      return message("engine-locked-flag");
    case "policy":
      return message("engine-locked-policy");
    default:
      return undefined;
  }
}

export function lockedRefusal(error: unknown): string | undefined {
  const locked = engineData(error)?.locked;
  return locked === undefined ? undefined : lockedNote(locked.layer, variableOf(locked.key));
}
