// Performing an action's effects in order (PLUGINS §7.4), and running an
// action that has no form: a context or global action, or a sign-in button.
// What the client does is behind ports, so each surface gives its own.

import { endSentence, reasonOf, withoutStop } from "../engine/errors";
import { sentence, valueRun, type Words } from "../i18n";
import { type Effect, effectsOf } from "./effects";
import type { PluginGateway } from "./gateway";
import { pluginReason } from "./pluginText";
import type { FormDocument } from "./schema";

export interface EffectPorts {
  toast: (message: Words) => void;
  copy: (text: string) => Promise<void>;
  /** Opens an `http` or `https` address in the default browser. */
  openUrl: (url: string) => Promise<void>;
  revealJob: (jobId: string) => void;
  /** Opens a sheet for the form; sending it runs `actionId` again with its values. */
  showForm: (form: FormDocument, actionId: string) => void;
  beginSignIn: (signInId: string, url: string) => void;
  /** Reads the description and option sources again. */
  refresh: () => void;
}

/** The plugin an effect came from and the action that returned it. */
export interface EffectSource {
  pluginName: string;
  actionId: string;
}

const REFUSED: Readonly<Record<Extract<Effect, { kind: "refused" }>["what"], (plugin: string) => Words>> = {
  openUrl: (plugin) => sentence("plugins-refused-open-url", { plugin }),
  beginSignIn: (plugin) => sentence("plugins-refused-sign-in", { plugin }),
  showForm: (plugin) => sentence("plugins-refused-form", { plugin }),
  copyText: (plugin) => sentence("plugins-refused-copy", { plugin }),
};

async function perform(effect: Effect, ports: EffectPorts, source: EffectSource): Promise<void> {
  switch (effect.kind) {
    case "showToast":
      return ports.toast(valueRun(effect.message));
    case "copyText":
      return ports.copy(effect.text).catch((error: unknown) => ports.toast(`Couldn't copy the text: ${endSentence(reasonOf(error))}`));
    case "openUrl":
      return ports.openUrl(effect.url).catch((error: unknown) => ports.toast(`Bitwire couldn't open the link: ${endSentence(reasonOf(error))}`));
    case "revealJob":
      return ports.revealJob(effect.jobId);
    case "showForm":
      return ports.showForm(effect.form, source.actionId);
    case "beginSignIn":
      return ports.beginSignIn(effect.signInId, effect.url);
    case "refresh":
      return ports.refresh();
    case "refused":
      return ports.toast(REFUSED[effect.what](source.pluginName));
  }
}

/** Each effect after the one before it is done. */
export async function performAll(effects: readonly Effect[], ports: EffectPorts, source: EffectSource): Promise<void> {
  for (const effect of effects) {
    await perform(effect, ports, source);
  }
}

export interface ActionCall {
  pluginId: string;
  pluginName: string;
  actionId: string;
  /** The label the person chose, for the failure's words. */
  label: string;
  jobIds: readonly string[];
  /** Run from a download the plugin failed for want of a sign-in: one the action begins retries, once done, the downloads that wait on it. */
  isFromFailedJob?: boolean;
}

/** Runs an action with no form and performs its effects; a failure is a toast with the engine's reason. */
export async function runAction(gateway: Pick<PluginGateway, "invoke">, call: ActionCall, ports: EffectPorts): Promise<void> {
  let raw: unknown[];
  try {
    raw = (await gateway.invoke({ id: call.pluginId, actionId: call.actionId, jobIds: [...call.jobIds], values: {} })).effects;
  } catch (error: unknown) {
    ports.toast(sentence("plugins-action-failed", { plugin: call.pluginName, action: call.label, reason: withoutStop(pluginReason(error)) }));
    return;
  }
  await performAll(effectsOf(raw), ports, { pluginName: call.pluginName, actionId: call.actionId });
}
