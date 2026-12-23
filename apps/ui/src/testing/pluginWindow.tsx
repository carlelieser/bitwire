// A window with plugins for DOM tests: the provider over a gated gateway,
// and a way to answer its first reads. Order is the test's answers.

import type { JSX } from "solid-js";

import { PluginsProvider } from "../plugins/context";
import type { SignInJobs } from "../plugins/signInRetry";
import type { PluginView } from "../plugins/wire";
import { GatedPlugins } from "./gatedPlugins";
import { ManualScheduler } from "./manualScheduler";
import { settleReads } from "./user";

export interface FakePlugin {
  id: string;
  name: string;
  status?: PluginView["status"];
  document: unknown;
  settings?: Record<string, unknown>;
  /** The `url` fields whose saved user name and password the engine took out of `settings`. */
  userInfoRemoved?: string[];
  /** The rest of its `plugin.list` row. */
  view?: Partial<PluginView>;
}

export const pluginView = (plugin: FakePlugin): PluginView => ({ id: plugin.id, name: plugin.name, version: "1.0.0", description: "", status: plugin.status ?? "enabled", isSideloaded: false, hasUi: true, capabilities: [], ...plugin.view });

/** Answers the list and every enabled plugin's description and settings. */
export async function answerReads(plugins: GatedPlugins, list: readonly FakePlugin[], canSideload = true): Promise<void> {
  plugins.take("list").answer({ plugins: list.map(pluginView), canSideload });
  await settleReads();
  for (const plugin of list.filter((each) => pluginView(each).status === "enabled")) {
    plugins.take("ui").answer({ id: plugin.id, document: plugin.document });
    plugins.take("getSettings").answer({ values: plugin.settings ?? {}, ...(plugin.userInfoRemoved === undefined ? {} : { userInfoRemoved: plugin.userInfoRemoved }) });
  }
  await settleReads();
}

export interface PluginWindow {
  plugins: GatedPlugins;
  scheduler: ManualScheduler;
  opened: string[];
  wrap: (children: () => JSX.Element) => JSX.Element;
}

/** `opened` lists the links the window's shell was asked to open; `jobs` are what a sign-in from a failed download retries. */
export function pluginWindow(jobs?: SignInJobs): PluginWindow {
  const plugins = new GatedPlugins();
  const scheduler = new ManualScheduler();
  const opened: string[] = [];
  const ports = { openWebLink: async (url: string) => void opened.push(url) };
  return {
    plugins,
    scheduler,
    opened,
    wrap: (children) => (
      <PluginsProvider gateway={plugins.gateway} scheduler={scheduler} ports={ports} {...(jobs === undefined ? {} : { jobs })}>
        {children()}
      </PluginsProvider>
    ),
  };
}
