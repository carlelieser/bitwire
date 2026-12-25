// A settings file others may read that the engine couldn't make private
// (P-139): the engine's typed start warning, and its sentence.

import type { SettingsView, StartWarning } from "../engine/rpc.gen";
import { withoutStop } from "../engine/errors";
import { type Sentence, sentence } from "../i18n";

export type ConfigNotPrivate = Extract<StartWarning, { kind: "config_not_private" }>;

/** The warning among the engine's start warnings, while it holds. */
export function configNotPrivate(view: SettingsView | undefined): ConfigNotPrivate | undefined {
  return view?.startWarnings?.find((warning): warning is ConfigNotPrivate => warning.kind === "config_not_private");
}

/** The sentence, naming the file in full and the engine's reason; with none, it ends at "private.". */
export function configNotPrivateText(warning: ConfigNotPrivate): Sentence {
  if (warning.reason === undefined) {
    return sentence("settings-config-not-private-no-reason", { path: warning.path });
  }
  return sentence("settings-config-not-private", { path: warning.path, reason: withoutStop(warning.reason) });
}
