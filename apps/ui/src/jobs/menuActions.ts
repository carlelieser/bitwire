// The one list of actions for the selected jobs, which the context menu and
// the multi-selection pane both offer (FEATURES §5 "Context menu").

import { type Accessor, createMemo } from "solid-js";

import type { MenuItemSpec } from "../components";
import { isPluginItem, pluginMenu, withPluginGroup } from "../plugins/menu";
import { usePlugins } from "../plugins/context";
import { contextItems, contributors } from "../plugins/surfaces";
import { type JobAction, menuGroups, type QueueChoice } from "./actions";
import { menuModel } from "./menuItems";
import type { Row } from "./table";

export interface JobMenuSource {
  /** The selected jobs the actions are about. */
  rows: Accessor<readonly Row[]>;
  queues: Accessor<readonly QueueChoice[]>;
  /** The engine is away: only file actions are listed. */
  isDimmed: Accessor<boolean>;
  onAction: (action: JobAction, ids: string[], queue?: string) => void;
}

export interface JobMenuActions {
  /** Items in groups: the app's own, then plugins', with Cancel… and Remove… last. */
  groups: Accessor<MenuItemSpec[][]>;
  /** Does what choosing the item `id` does. */
  select: (id: string) => void;
}

/** Call within a component: it reads the window's plugins. */
export function createJobMenu(source: JobMenuSource): JobMenuActions {
  const model = createMemo(() => menuModel(menuGroups(source.rows(), source.isDimmed(), source.queues())));
  const plugins = usePlugins();
  const forPlugins = createMemo(() => pluginMenu(plugins === undefined || source.isDimmed() ? [] : contextItems(contributors(plugins.entries()), source.rows().map((row) => row.job), plugins.gateway.jobFields)));
  const runPlugin = (id: string) => {
    const call = forPlugins().calls.get(id);
    if (call !== undefined) {
      void plugins?.runner.run(call);
    }
  };
  const choose = (id: string) => {
    const choice = model().choices.get(id);
    if (choice !== undefined) {
      source.onAction(choice.action, choice.ids, choice.queue);
    }
  };
  return {
    groups: () => withPluginGroup(model().groups, forPlugins().group),
    select: (id) => (isPluginItem(id) ? runPlugin(id) : choose(id)),
  };
}
