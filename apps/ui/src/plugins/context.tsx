// What every surface of a window reads plugins from: the gateway, the live
// list of what each plugin adds, and the runner that performs their
// actions. A window without a provider, and one whose gateway has no
// plugins, shows nothing of them.

import { createContext, createSignal, type JSX, onCleanup, Show, useContext } from "solid-js";

import { toasts } from "../components";
import { BROWSER_SCHEDULER, type Scheduler } from "../engine/scheduler";
import { type ContributionsState, type PluginEntry, PluginContributions } from "./contributions";
import { engineGateway } from "./engineGateway";
import type { PluginGateway } from "./gateway";
import { PluginHost } from "./PluginHost";
import { PluginRunner, type WindowPorts } from "./runner";
import type { SignInJobs } from "./signInRetry";

export interface Plugins {
  gateway: PluginGateway;
  scheduler: Scheduler;
  contributions: PluginContributions;
  runner: PluginRunner;
  /** The list as it is now, read reactively. */
  view: () => ContributionsState;
  /** Every plugin's entry while the list is loaded, read reactively. */
  entries: () => readonly PluginEntry[];
}

const NONE = engineGateway();

/** A window with no shell of its own opens nothing. */
const NO_PORTS: WindowPorts = { openWebLink: () => Promise.reject(new Error("This window can't open links")) };

const PluginsContext = createContext<Plugins>();

/** Plugin effects copy without a toast of their own (FEATURES §5 "Plugins"). */
const writeText = (text: string) => navigator.clipboard.writeText(text);

export interface PluginsOptions {
  gateway: PluginGateway;
  scheduler?: Scheduler;
  ports?: WindowPorts;
  /** The window's jobs, which a sign-in from a failed download retries. */
  jobs?: SignInJobs;
}

/** Follows the gateway's list for as long as the owner lives. */
export function createPlugins(options: PluginsOptions): Plugins {
  const contributions = new PluginContributions(options.gateway, options.scheduler ?? BROWSER_SCHEDULER);
  const [view, setView] = createSignal(contributions.view);
  onCleanup(contributions.subscribe(() => setView(contributions.view)));
  contributions.start();
  onCleanup(() => contributions.stop());
  const runner = new PluginRunner({
    gateway: options.gateway,
    contributions,
    ports: options.ports ?? NO_PORTS,
    toast: (message) => void toasts.show({ message }),
    copy: writeText,
    ...(options.jobs === undefined ? {} : { jobs: options.jobs }),
  });
  return { gateway: options.gateway, scheduler: options.scheduler ?? BROWSER_SCHEDULER, contributions, runner, view, entries: () => (view().kind === "loaded" ? contributions.entries : []) };
}

export interface PluginsProviderProps {
  gateway?: PluginGateway | undefined;
  scheduler?: Scheduler;
  ports?: WindowPorts;
  jobs?: SignInJobs;
  children: JSX.Element;
}

export function PluginsProvider(props: PluginsProviderProps) {
  const plugins = createPlugins({
    gateway: props.gateway ?? NONE,
    ...(props.scheduler === undefined ? {} : { scheduler: props.scheduler }),
    ...(props.ports === undefined ? {} : { ports: props.ports }),
    ...(props.jobs === undefined ? {} : { jobs: props.jobs }),
  });
  return (
    <PluginsContext.Provider value={plugins}>
      {props.children}
      <Show when={plugins.gateway.isAvailable}>
        <PluginHost plugins={plugins} runner={plugins.runner} />
      </Show>
    </PluginsContext.Provider>
  );
}

/** The window's plugins; without a provider, none. */
export function usePlugins(): Plugins | undefined {
  return useContext(PluginsContext);
}

/** The window's plugins when its engine has any. */
export function useAvailablePlugins(): Plugins | undefined {
  const plugins = usePlugins();
  return plugins?.gateway.isAvailable === true ? plugins : undefined;
}
