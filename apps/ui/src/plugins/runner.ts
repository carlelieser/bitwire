// A window's plugin work: running actions and performing their effects,
// the one form sheet and the one sign-in sheet open at a time, and what
// `plugin.changed` does to them (PLUGINS §7.4, FEATURES §5 "Plugins").

import { endSentence, reasonOf } from "../engine/errors";
import type { PluginContributions } from "./contributions";
import { checkForm } from "./decode";
import { type Effect, effectsOf } from "./effects";
import type { PluginGateway } from "./gateway";
import { type ActionCall, type EffectPorts, performAll, runAction } from "./perform";
import type { FormDocument } from "./schema";
import type { PluginChangedEvent } from "./wire";

/** What only the window's shell can do. */
export interface WindowPorts {
  openWebLink: (url: string) => Promise<void>;
}

export interface RunnerDeps {
  gateway: PluginGateway;
  contributions: Pick<PluginContributions, "reload">;
  ports: WindowPorts;
  toast: (message: string) => void;
  copy: (text: string) => Promise<void>;
}

/** A form the window shows; sending it calls `send`. */
export interface OpenForm {
  /** New for every form, so a sheet is drawn afresh. */
  key: number;
  pluginId: string;
  pluginName: string;
  form: FormDocument;
  jobIds: readonly string[];
  /** The action a sent form's effects came from, for their words; `answer` for a job's question. */
  actionId: string;
  send: (values: Record<string, unknown>) => Promise<unknown[] | undefined>;
}

export interface OpenSignIn {
  pluginId: string;
  pluginName: string;
  signInId: string;
}

const SIGN_IN_ENDS: Readonly<Record<"failed" | "expired", (plugin: string) => string>> = {
  failed: (plugin) => `Signing in to ${plugin} didn't finish.`,
  expired: (plugin) => `Signing in to ${plugin} stopped after 10 minutes.`,
};

export class PluginRunner {
  private openForm: OpenForm | undefined;
  private openSignIn: OpenSignIn | undefined;
  private reveal: ((jobId: string) => void) | undefined;
  private forms = 0;
  private readonly listeners = new Set<() => void>();

  constructor(private readonly deps: RunnerDeps) {}

  get form(): OpenForm | undefined {
    return this.openForm;
  }

  get signIn(): OpenSignIn | undefined {
    return this.openSignIn;
  }

  subscribe(listener: () => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  private changed(): void {
    this.listeners.forEach((listener) => listener());
  }

  /** Where `revealJob` goes: the job list of this window. */
  onReveal(reveal: (jobId: string) => void): () => void {
    this.reveal = reveal;
    return () => {
      if (this.reveal === reveal) {
        this.reveal = undefined;
      }
    };
  }

  /** The ports effects from `pluginId` use; `jobIds` are what a form they show acts on. */
  portsFor(call: Pick<ActionCall, "pluginId" | "pluginName" | "jobIds">): EffectPorts {
    return {
      toast: this.deps.toast,
      copy: this.deps.copy,
      openUrl: this.deps.ports.openWebLink,
      revealJob: (jobId) => this.reveal?.(jobId),
      showForm: (form, actionId) => this.showForm({ ...call, form, actionId, send: (values) => this.invokeWith(call, actionId, values) }),
      beginSignIn: (signInId, url) => this.beginSignIn({ pluginId: call.pluginId, pluginName: call.pluginName, signInId }, url),
      refresh: () => this.deps.contributions.reload(),
    };
  }

  private async invokeWith(call: Pick<ActionCall, "pluginId" | "jobIds">, actionId: string, values: Record<string, unknown>): Promise<unknown[]> {
    return (await this.deps.gateway.invoke({ id: call.pluginId, actionId, jobIds: [...call.jobIds], values })).effects;
  }

  /** A link a panel shows; a failure says why in a toast. */
  openLink(url: string): void {
    this.deps.ports.openWebLink(url).catch((error: unknown) => this.deps.toast(`Bitwire couldn't open the link: ${endSentence(reasonOf(error))}`));
  }

  /** Runs an action with no form of its own. */
  run(call: ActionCall): Promise<void> {
    return runAction(this.deps.gateway, call, this.portsFor(call));
  }

  /** The effects a sent form or a pressed button answered with. */
  perform(effects: readonly Effect[], call: Pick<ActionCall, "pluginId" | "pluginName" | "jobIds" | "actionId">): Promise<void> {
    return performAll(effects, this.portsFor(call), { pluginName: call.pluginName, actionId: call.actionId });
  }

  /** **Answer…**: the job's `needs-input` form, sent with `job.answer`. */
  answer(jobId: string, plugin: { id: string; name: string }, raw: unknown): void {
    const checked = checkForm(raw);
    if (!checked.isValid) {
      this.deps.toast(`${plugin.name} asked a question Bitwire can't show.`);
      return;
    }
    const send = (values: Record<string, unknown>) => this.deps.gateway.answer(jobId, values).then(() => undefined);
    this.showForm({ pluginId: plugin.id, pluginName: plugin.name, jobIds: [jobId], actionId: "answer", form: checked.value, send });
  }

  /** **Turn on {plugin}**. */
  async turnOn(plugin: { id: string; name: string }): Promise<void> {
    try {
      await this.deps.gateway.enable(plugin.id);
    } catch (error: unknown) {
      this.deps.toast(`Couldn't turn on ${plugin.name}: ${endSentence(reasonOf(error))}`);
    }
  }

  private showForm(form: Omit<OpenForm, "key">): void {
    this.forms += 1;
    this.openForm = { ...form, key: this.forms };
    this.changed();
  }

  closeForm(): void {
    this.openForm = undefined;
    this.changed();
  }

  private beginSignIn(signIn: OpenSignIn, url: string): void {
    this.openSignIn = signIn;
    this.changed();
    this.deps.ports.openWebLink(url).catch((error: unknown) => {
      this.closeSignIn();
      this.deps.toast(`Bitwire couldn't open the sign-in: ${endSentence(reasonOf(error))}`);
    });
  }

  /** **Cancel** closes the sheet; the engine ends the flow itself. */
  closeSignIn(): void {
    this.openSignIn = undefined;
    this.changed();
  }

  /** A sign-in that ended closes its sheet; one that finished performs its effects. */
  heard(event: PluginChangedEvent): void {
    const signIn = this.openSignIn;
    if (event.signIn === undefined || signIn?.signInId !== event.signIn.signInId) {
      return;
    }
    this.closeSignIn();
    const outcome = event.signIn.outcome;
    if (outcome === "done") {
      void this.perform(effectsOf(event.signIn.effects), { ...signIn, jobIds: [], actionId: "signIn" });
      return;
    }
    this.deps.toast(SIGN_IN_ENDS[outcome](signIn.pluginName));
  }
}
