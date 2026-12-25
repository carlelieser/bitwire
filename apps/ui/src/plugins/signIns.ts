// The links and sign-ins a plugin asks a window to open (FEATURES §5
// "Plugins"): the question that names where each goes, and the sheet that
// waits for a sign-in in the browser until `plugin.changed` ends it.

import { endSentence, reasonOf } from "../engine/errors";
import { sentence, type Words } from "../i18n";
import type { PluginChangedEvent } from "./wire";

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

const SIGN_IN_ENDS: Readonly<Record<"failed" | "expired", (plugin: string) => Words>> = {
  failed: (plugin) => sentence("plugins-sign-in-failed", { plugin }),
  expired: (plugin) => sentence("plugins-sign-in-expired", { plugin }),
};

/** A plugin that goes while its sign-in is asked about or open ends it. */
const PLUGIN_GONE: Readonly<Record<"disabled" | "uninstalled", (plugin: string) => Words>> = {
  disabled: (plugin) => sentence("plugins-sign-in-disabled", { plugin }),
  uninstalled: (plugin) => sentence("plugins-sign-in-uninstalled", { plugin }),
};

export interface PluginLinksDeps {
  openWebLink: (url: string) => Promise<void>;
  toast: (message: Words) => void;
  /** What the window shows changed. */
  changed: () => void;
  /** A sign-in is done: its effects are to be performed. */
  signedIn: (signIn: OpenSignIn, effects: unknown[]) => void;
}

/**
 * Questions are asked one at a time, in the order they came: a sign-in
 * waits its turn, while a plain link that comes as another question waits
 * is dropped, so the question can't change under the person's pointer.
 * Each sign-in is kept by its id from **Open** until the engine ends it, so
 * its outcome finds it whichever is on screen; the sheet shows the oldest.
 */
export class PluginLinks {
  private questions: AskedLink[] = [];
  private readonly pending = new Map<string, OpenSignIn>();

  constructor(private readonly deps: PluginLinksDeps) {}

  get link(): AskedLink | undefined {
    return this.questions[0];
  }

  get signIn(): OpenSignIn | undefined {
    return this.pending.values().next().value;
  }

  ask(link: AskedLink): void {
    if (link.signIn === undefined && this.questions.length > 0) {
      return;
    }
    this.questions = [...this.questions, link];
    this.deps.changed();
  }

  /** **Open**: the link opens, or the sign-in starts; a failure says why in a toast. */
  confirm(): void {
    const [link, ...rest] = this.questions;
    this.questions = rest;
    this.deps.changed();
    if (link?.signIn !== undefined) {
      this.startSignIn(link.signIn, link.url);
    } else if (link !== undefined) {
      this.deps.openWebLink(link.url).catch((error: unknown) => this.deps.toast(`Bitwire couldn't open the link: ${endSentence(reasonOf(error))}`));
    }
  }

  /** **Cancel**: nothing opens, and a sign-in is not started. */
  cancel(): void {
    this.questions = this.questions.slice(1);
    this.deps.changed();
  }

  private startSignIn(signIn: OpenSignIn, url: string): void {
    this.pending.set(signIn.signInId, signIn);
    this.deps.changed();
    this.deps.openWebLink(url).catch((error: unknown) => {
      this.closeSignIn(signIn.signInId);
      this.deps.toast(`Bitwire couldn't open the sign-in: ${endSentence(reasonOf(error))}`);
    });
  }

  /** **Cancel** closes the sign-in's sheet; the engine ends the flow itself. */
  closeSignIn(signInId: string): void {
    this.pending.delete(signInId);
    this.deps.changed();
  }

  /** The sign-in the engine ended, opened or still asked about; it is no longer waited for. */
  private take(signInId: string): OpenSignIn | undefined {
    const open = this.pending.get(signInId);
    const asked = this.questions.find((question) => question.signIn?.signInId === signInId);
    this.pending.delete(signInId);
    this.questions = this.questions.filter((question) => question !== asked);
    return open ?? asked?.signIn;
  }

  /** A sign-in that ended closes; one that finished performs its effects. A plugin that went ends its sign-ins. */
  heard(event: PluginChangedEvent): void {
    if (event.change === "disabled" || event.change === "uninstalled") {
      this.pluginGone(event.id, PLUGIN_GONE[event.change]);
      return;
    }
    const signIn = event.signIn === undefined ? undefined : this.take(event.signIn.signInId);
    if (signIn === undefined || event.signIn === undefined) {
      return;
    }
    this.deps.changed();
    const outcome = event.signIn.outcome;
    if (outcome === "done") {
      this.deps.signedIn(signIn, event.signIn.effects);
      return;
    }
    this.deps.toast(SIGN_IN_ENDS[outcome](signIn.pluginName));
  }

  private pluginGone(pluginId: string, words: (plugin: string) => Words): void {
    const isOfPlugin = (signIn: OpenSignIn | undefined) => signIn?.pluginId === pluginId;
    const ended = [...this.pending.values(), ...this.questions.map((question) => question.signIn)].filter(isOfPlugin);
    if (ended.length === 0) {
      return;
    }
    this.questions = this.questions.filter((question) => !isOfPlugin(question.signIn));
    [...this.pending.values()].filter(isOfPlugin).forEach((signIn) => this.pending.delete(signIn.signInId));
    this.deps.changed();
    this.deps.toast(words(ended[0]?.pluginName ?? ""));
  }
}
