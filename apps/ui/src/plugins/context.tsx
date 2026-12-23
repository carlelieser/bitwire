// What every surface of a window reads plugins from: the gateway and the
// live list of what each plugin adds. A window without a provider, and one
// whose gateway has no plugins, shows nothing of them.

import { createContext, createSignal, type JSX, onCleanup, useContext } from "solid-js";

import { BROWSER_SCHEDULER, type Scheduler } from "../engine/scheduler";
import { type ContributionsState, type PluginEntry, PluginContributions } from "./contributions";
import { engineGateway } from "./engineGateway";
import type { PluginGateway } from "./gateway";

export interface Plugins {
  gateway: PluginGateway;
  scheduler: Scheduler;
  contributions: PluginContributions;
  /** The list as it is now, read reactively. */
  view: () => ContributionsState;
  /** Every plugin's entry while the list is loaded, read reactively. */
  entries: () => readonly PluginEntry[];
}

const NONE = engineGateway();

const PluginsContext = createContext<Plugins>();

/** Follows `gateway`'s list for as long as the owner lives. */
export function createPlugins(gateway: PluginGateway, scheduler: Scheduler = BROWSER_SCHEDULER): Plugins {
  const contributions = new PluginContributions(gateway, scheduler);
  const [view, setView] = createSignal(contributions.view);
  onCleanup(contributions.subscribe(() => setView(contributions.view)));
  contributions.start();
  onCleanup(() => contributions.stop());
  return { gateway, scheduler, contributions, view, entries: () => (view().kind === "loaded" ? contributions.entries : []) };
}

export function PluginsProvider(props: { gateway?: PluginGateway | undefined; scheduler?: Scheduler; children: JSX.Element }) {
  const plugins = createPlugins(props.gateway ?? NONE, props.scheduler);
  return <PluginsContext.Provider value={plugins}>{props.children}</PluginsContext.Provider>;
}

/** The window's plugins; without a provider, none. */
export function usePlugins(): Plugins | undefined {
  return useContext(PluginsContext);
}
