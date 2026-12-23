// A window's plugin work: running actions and performing their effects,
// the one form sheet open at a time, the links and sign-ins they open, and
// what `plugin.changed` does to them (PLUGINS §7.4, FEATURES §5 "Plugins").

import { endSentence, reasonOf } from "../engine/errors";
import type { PluginContributions } from "./contributions";
import { checkForm } from "./decode";
import { type Effect, effectsOf } from "./effects";
import type { PluginGateway } from "./gateway";
import { type ActionCall, type EffectPorts, performAll, runAction } from "./perform";
import { pluginReason } from "./pluginText";
import type { FormDocument } from "./schema";
import { type SignInJobs, waitingOnSignIn } from "./signInRetry";
import { type AskedLink, type OpenSignIn, placeOf, PluginLinks } from "./signIns";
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
  /** The window's jobs, which a sign-in started from a failed download retries; none in a window without a job list. */
  jobs?: SignInJobs;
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
  /** Shown by an action run from a download the plugin failed for want of a sign-in, so a sign-in its effects begin retries it too. */
  isFromFailedJob?: boolean;
  send: (values: Record<string, unknown>) => Promise<unknown[] | undefined>;
}

export class PluginRunner {
  private openForm: OpenForm | undefined;
  private reveal: ((jobId: string) => void) | undefined;
  private forms = 0;
  private readonly listeners = new Set<() => void>();
  private readonly links: PluginLinks;

  constructor(private readonly deps: RunnerDeps) {
    this.links = new PluginLinks({ openWebLink: (url) => deps.ports.openWebLink(url), toast: deps.toast, changed: () => this.changed(), signedIn: (signIn, effects) => void this.signedIn(signIn, effects) });
  }

  get form(): OpenForm | undefined {
    return this.openForm;
  }

  get signIn(): OpenSignIn | undefined {
    return this.links.signIn;
  }

  get link(): AskedLink | undefined {
    return this.links.link;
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
  portsFor(call: Pick<ActionCall, "pluginId" | "pluginName" | "jobIds" | "isFromFailedJob">): EffectPorts {
    return {
      toast: this.deps.toast,
      copy: this.deps.copy,
      openUrl: async (url) => this.links.ask({ pluginName: call.pluginName, url, place: placeOf(url) }),
      revealJob: (jobId) => this.reveal?.(jobId),
      showForm: (form, actionId) => this.showForm({ ...call, form, actionId, send: (values) => this.invokeWith(call, actionId, values) }),
      beginSignIn: (signInId, url) => this.beginSignIn({ pluginId: call.pluginId, pluginName: call.pluginName, signInId, ...(call.isFromFailedJob === true ? { isFromFailedJob: true } : {}) }, url),
      refresh: () => this.deps.contributions.reload(),
    };
  }

  private async invokeWith(call: Pick<ActionCall, "pluginId" | "jobIds">, actionId: string, values: Record<string, unknown>): Promise<unknown[]> {
    return (await this.deps.gateway.invoke({ id: call.pluginId, actionId, jobIds: [...call.jobIds], values })).effects;
  }

  /** A link a panel of `pluginName` shows; it opens once the person confirms. */
  openLink(url: string, pluginName: string): void {
    this.links.ask({ pluginName, url, place: placeOf(url) });
  }

  /** **Open** on the question asked. */
  confirmLink(): void {
    this.links.confirm();
  }

  /** **Cancel** on the question asked. */
  cancelLink(): void {
    this.links.cancel();
  }

  /** Runs an action with no form of its own. */
  run(call: ActionCall): Promise<void> {
    return runAction(this.deps.gateway, call, this.portsFor(call));
  }

  /** The effects a sent form or a pressed button answered with. */
  perform(effects: readonly Effect[], call: Pick<ActionCall, "pluginId" | "pluginName" | "jobIds" | "actionId" | "isFromFailedJob">): Promise<void> {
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
      this.deps.toast(`Couldn't turn on ${plugin.name}: ${endSentence(pluginReason(error))}`);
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
    this.links.ask({ pluginName: signIn.pluginName, url, place: placeOf(url), signIn });
  }

  /** **Cancel** on a sign-in's sheet. */
  closeSignIn(signInId: string): void {
    this.links.closeSignIn(signInId);
  }

  /** What `plugin.changed` does to the links and sign-ins under way. */
  heard(event: PluginChangedEvent): void {
    this.links.heard(event);
  }

  private async signedIn(signIn: OpenSignIn, effects: unknown[]): Promise<void> {
    const { isFromFailedJob, ...source } = signIn;
    await this.perform(effectsOf(effects), { ...source, jobIds: [], actionId: "signIn" });
    const jobs = this.deps.jobs;
    if (isFromFailedJob !== true || jobs === undefined) {
      return;
    }
    try {
      const ids = await waitingOnSignIn(jobs, this.deps.gateway, signIn.pluginId);
      if (ids.length > 0) {
        await jobs.retry(ids);
      }
    } catch (error: unknown) {
      this.deps.toast(`Signed in to ${signIn.pluginName}, but Bitwire couldn't retry its downloads: ${endSentence(reasonOf(error))}`);
    }
  }
}
