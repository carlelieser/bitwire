import type { SettingsView, StartWarning } from "../engine/rpc.gen";
import { withoutStop } from "../engine/errors";
import { type Sentence, sentence } from "../i18n";

export type ConfigNotPrivate = Extract<StartWarning, { kind: "config_not_private" }>;

export function configNotPrivate(view: SettingsView | undefined): ConfigNotPrivate | undefined {
  return view?.startWarnings?.find((warning): warning is ConfigNotPrivate => warning.kind === "config_not_private");
}

export function configNotPrivateText(warning: ConfigNotPrivate): Sentence {
  if (warning.reason === undefined) {
    return sentence("settings-config-not-private-no-reason", { path: warning.path });
  }
  return sentence("settings-config-not-private", { path: warning.path, reason: withoutStop(warning.reason) });
}
