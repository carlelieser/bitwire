// A window's plugin work: running actions and performing their effects,
// the one form sheet and the one sign-in sheet open at a time, and what
// `plugin.changed` does to them (PLUGINS §7.4, FEATURES §5 "Plugins").

import { endSentence, reasonOf } from "../engine/errors";
import type { PluginContributions } from "./contributions";
import { checkForm } from "./decode";
import { type Effect, effectsOf } from "./effects";
import type { PluginGateway } from "./gateway";
import { type ActionCall, type EffectPorts, performAll, runAction } from "./perform";
import { pluginReason } from "./pluginText";
import type { FormDocument } from "./schema";
import { type SignInJobs, waitingOnSignIn } from "./signInRetry";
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
  send: (values: Record<string, unknown>) => Promise<unknown[] | undefined>;
}

export interface OpenSignIn {
  pluginId: string;
  pluginName: string;
  signInId: string;
  /**
   * Started from a download the plugin failed for want of it: once it is
   * done, after its effects, every download that waits on it is retried;
   * never when it failed, expired, was cancelled, or the plugin went.
   */
  isFromFailedJob?: boolean;
}

/** A link or a sign-in a plugin asked to open, waiting for **Open** (FEATURES §5 "Plugins"). */
export interface AskedLink {
  pluginName: string;
  url: string;
  /** Where it goes: the host as the address names it, and its port when given. */
  place: string;
  /** The sign-in it starts; none for a plain link. */
  signIn?: OpenSignIn;
}

/** The host in Punycode, never a user name or password, and the port when the address gives one. */
export function placeOf(url: string): string {
  const address = new URL(url);
  return address.port === "" ? address.hostname : `${address.hostname}:${address.port}`;
}

const SIGN_IN_ENDS: Readonly<Record<"failed" | "expired", (plugin: string) => string>> = {
  failed: (plugin) => `Signing in to ${plugin} didn't finish.`,
  expired: (plugin) => `Signing in to ${plugin} stopped after 10 minutes.`,
};

/** A plugin that goes while its sign-in is asked about or open ends it. */
const PLUGIN_GONE: Readonly<Record<"disabled" | "uninstalled", (plugin: string) => string>> = {
  disabled: (plugin) => `Signing in to ${plugin} stopped: it was turned off.`,
  uninstalled: (plugin) => `Signing in to ${plugin} stopped: it was uninstalled.`,
};

export class PluginRunner {
  private openForm: OpenForm | undefined;
  private openSignIn: OpenSignIn | undefined;
  private askedLink: AskedLink | undefined;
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

  get link(): AskedLink | undefined {
    return this.askedLink;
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
      openUrl: async (url) => this.askToOpen({ pluginName: call.pluginName, url, place: placeOf(url) }),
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
    this.askToOpen({ pluginName, url, place: placeOf(url) });
  }

  /** While one link waits for an answer, another is dropped, so the question can't change under the person's pointer. */
  private askToOpen(link: AskedLink): void {
    if (this.askedLink !== undefined) {
      return;
    }
    this.askedLink = link;
    this.changed();
  }

  /** **Open**: the link opens, or the sign-in starts; a failure says why in a toast. */
  confirmLink(): void {
    const link = this.askedLink;
    this.askedLink = undefined;
    this.changed();
    if (link?.signIn !== undefined) {
      this.startSignIn(link.signIn, link.url);
    } else if (link !== undefined) {
      this.deps.ports.openWebLink(link.url).catch((error: unknown) => this.deps.toast(`Bitwire couldn't open the link: ${endSentence(reasonOf(error))}`));
    }
  }

  /** **Cancel**: nothing opens, and a sign-in is not started. */
  cancelLink(): void {
    this.askedLink = undefined;
    this.changed();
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
    this.askToOpen({ pluginName: signIn.pluginName, url, place: placeOf(url), signIn });
  }

  private startSignIn(signIn: OpenSignIn, url: string): void {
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

  /** A sign-in that ended closes its sheet; one that finished performs its effects. A plugin that went ends its sign-in. */
  heard(event: PluginChangedEvent): void {
    if (event.change === "disabled" || event.change === "uninstalled") {
      this.pluginGone(event.id, PLUGIN_GONE[event.change]);
      return;
    }
    const signIn = this.openSignIn;
    if (event.signIn === undefined || signIn?.signInId !== event.signIn.signInId) {
      return;
    }
    this.closeSignIn();
    const outcome = event.signIn.outcome;
    if (outcome === "done") {
      void this.signedIn(signIn, event.signIn.effects);
      return;
    }
    this.deps.toast(SIGN_IN_ENDS[outcome](signIn.pluginName));
  }

  private pluginGone(pluginId: string, words: (plugin: string) => string): void {
    const asked = this.askedLink?.signIn?.pluginId === pluginId ? this.askedLink : undefined;
    const open = this.openSignIn?.pluginId === pluginId ? this.openSignIn : undefined;
    const ended = open ?? asked?.signIn;
    if (ended === undefined) {
      return;
    }
    this.askedLink = asked === undefined ? this.askedLink : undefined;
    this.openSignIn = open === undefined ? this.openSignIn : undefined;
    this.changed();
    this.deps.toast(words(ended.pluginName));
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
