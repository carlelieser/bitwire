// The links and sign-ins a plugin asks a window to open (FEATURES §5
// "Plugins"): the question that names where each goes, and the sheet that
// waits for a sign-in in the browser until `plugin.changed` ends it.

import { endSentence, reasonOf } from "../engine/errors";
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

const SIGN_IN_ENDS: Readonly<Record<"failed" | "expired", (plugin: string) => string>> = {
  failed: (plugin) => `Signing in to ${plugin} didn't finish.`,
  expired: (plugin) => `Signing in to ${plugin} stopped after 10 minutes.`,
};

/** A plugin that goes while its sign-in is asked about or open ends it. */
const PLUGIN_GONE: Readonly<Record<"disabled" | "uninstalled", (plugin: string) => string>> = {
  disabled: (plugin) => `Signing in to ${plugin} stopped: it was turned off.`,
  uninstalled: (plugin) => `Signing in to ${plugin} stopped: it was uninstalled.`,
};

export interface PluginLinksDeps {
  openWebLink: (url: string) => Promise<void>;
  toast: (message: string) => void;
  /** What the window shows changed. */
  changed: () => void;
  /** A sign-in is done: its effects are to be performed. */
  signedIn: (signIn: OpenSignIn, effects: unknown[]) => void;
}

export class PluginLinks {
  private askedLink: AskedLink | undefined;
  private openSignIn: OpenSignIn | undefined;

  constructor(private readonly deps: PluginLinksDeps) {}

  get link(): AskedLink | undefined {
    return this.askedLink;
  }

  get signIn(): OpenSignIn | undefined {
    return this.openSignIn;
  }

  /** While one link waits for an answer, another is dropped, so the question can't change under the person's pointer. */
  ask(link: AskedLink): void {
    if (this.askedLink !== undefined) {
      return;
    }
    this.askedLink = link;
    this.deps.changed();
  }

  /** **Open**: the link opens, or the sign-in starts; a failure says why in a toast. */
  confirm(): void {
    const link = this.askedLink;
    this.askedLink = undefined;
    this.deps.changed();
    if (link?.signIn !== undefined) {
      this.startSignIn(link.signIn, link.url);
    } else if (link !== undefined) {
      this.deps.openWebLink(link.url).catch((error: unknown) => this.deps.toast(`Bitwire couldn't open the link: ${endSentence(reasonOf(error))}`));
    }
  }

  /** **Cancel**: nothing opens, and a sign-in is not started. */
  cancel(): void {
    this.askedLink = undefined;
    this.deps.changed();
  }

  private startSignIn(signIn: OpenSignIn, url: string): void {
    this.openSignIn = signIn;
    this.deps.changed();
    this.deps.openWebLink(url).catch((error: unknown) => {
      this.closeSignIn();
      this.deps.toast(`Bitwire couldn't open the sign-in: ${endSentence(reasonOf(error))}`);
    });
  }

  /** **Cancel** closes the sheet; the engine ends the flow itself. */
  closeSignIn(): void {
    this.openSignIn = undefined;
    this.deps.changed();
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
      this.deps.signedIn(signIn, event.signIn.effects);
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
    this.deps.changed();
    this.deps.toast(words(ended.pluginName));
  }
}
