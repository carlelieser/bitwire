import { createMemo } from "solid-js";

import { Menu, type MenuAnchor, toasts } from "../components";
import { entryIds, type JobAction, menuGroups, type QueueChoice } from "./actions";
import { menuModel } from "./menuItems";
import type { Row } from "./table";
import { usePlugins } from "../plugins/context";
import { contextItems, contributors } from "../plugins/surfaces";
import { isPluginItem, pluginMenu, withPluginGroup } from "../plugins/menu";

export interface JobMenuProps {
  /** The rows the list holds of the selected jobs: what the menu lists. */
  rows: readonly Row[];
  /** Runs the chosen item on every selected job's row, read from the engine where the list holds none. */
  withSelected: (run: (rows: readonly Row[]) => void) => void;
  queues: readonly QueueChoice[];
  /** The engine is away: only file actions are listed. */
  isDimmed: boolean;
  /** `null` while closed. */
  anchor: MenuAnchor | null;
  onAction: (action: JobAction, ids: string[], queue?: string) => void;
  onClose: () => void;
}

/** A plugin's action whose `when` fails for a selected job the list did not hold (FEATURES §5 "Plugin surfaces in the main window"). */
export const notForEvery = (label: string) => `${label} doesn't apply to every selected download, so it wasn't run.`;

/** The context menu of the selected jobs (FEATURES §5 "Context menu"). */
export function JobMenu(props: JobMenuProps) {
  const model = createMemo(() => menuModel(menuGroups(props.rows, props.isDimmed, props.queues)));
  const plugins = usePlugins();
  const forPlugins = createMemo(() => pluginMenu(plugins === undefined || props.isDimmed ? [] : contextItems(contributors(plugins.entries()), props.rows.map((row) => row.job), plugins.gateway.jobFields)));
  /** A plugin's action acts on every selected job: its `when` is weighed again on all their rows, and it runs only if it holds for each; if not, a toast says so. */
  const runPlugin = (id: string) => {
    const listed = forPlugins().calls.get(id);
    if (plugins === undefined || listed === undefined) {
      return;
    }
    props.withSelected((rows) => {
      const call = pluginMenu(contextItems(contributors(plugins.entries()), rows.map((row) => row.job), plugins.gateway.jobFields)).calls.get(id);
      return call === undefined ? toasts.show({ message: notForEvery(listed.label) }) : void plugins.runner.run(call);
    });
  };
  const select = (id: string) => {
    const choice = model().choices.get(id);
    if (choice !== undefined) {
      props.withSelected((rows) => props.onAction(choice.action, entryIds(menuGroups(rows, props.isDimmed, props.queues), choice), choice.queue));
    }
  };
  const groups = () => withPluginGroup(model().groups, forPlugins().group);
  return <Menu label="Download actions" anchor={groups().length === 0 ? null : props.anchor} groups={groups()} onSelect={(id) => (isPluginItem(id) ? runPlugin(id) : select(id))} onClose={props.onClose} />;
}
