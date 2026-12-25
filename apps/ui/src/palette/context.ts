// What the palette reads from the job view, gathered once.

import { sentence } from "../i18n";
import { menuGroups, queueChoices } from "../jobs/actions";
import type { JobsData } from "../jobs/data";
import type { SpeedLimit } from "../limits/speedLimit";
import type { SelectedJobs } from "../jobs/selected";
import type { ClientSettingsStore } from "../settings/client";
import { type ActionDeps, paletteActions } from "./actions";
import type { PaletteContext } from "./commands";
import type { Item } from "./model";
import { type Plugins, usePlugins } from "../plugins/context";
import { globalCall } from "../plugins/menu";
import { contributors, paletteItems } from "../plugins/surfaces";

export interface ContextDeps extends ActionDeps {
  data: Pick<JobsData, "counts" | "queueNames" | "categoryLabels">;
  chosen: Pick<SelectedJobs, "selected">;
  isDimmed: () => boolean;
  isMac: boolean;
  client: Pick<ClientSettingsStore, "settings" | "patch">;
  limit: Pick<SpeedLimit, "current" | "presets">;
}

/** Each plugin's palette actions, run as the context menu's are. */
function pluginItems(plugins: Plugins | undefined): () => Item[] {
  if (plugins === undefined) {
    return () => [];
  }
  return () =>
    paletteItems(contributors(plugins.entries())).map((item) => ({
      id: `plugin:${item.pluginId}/${item.action.id}`,
      group: "Plugin actions",
      label: `${item.pluginName}: ${item.action.label}`,
      words: sentence("plugins-palette-action", { plugin: item.pluginName, action: item.action.label }),
      run: () => void plugins.runner.run(globalCall(item)),
    }));
}

/** Read when the palette opens and as it changes, so it always reflects the list now. */
export function createPaletteContext(deps: ContextDeps): () => PaletteContext {
  const actions = paletteActions(deps);
  const found = usePlugins();
  const plugins = pluginItems(found);
  const hasPlugins = found?.gateway.isAvailable === true;
  return () => ({
    isDimmed: deps.isDimmed(),
    isMac: deps.isMac,
    selection: menuGroups(deps.chosen.selected(), deps.isDimmed(), queueChoices(deps.data.queueNames())),
    queueNames: deps.data.queueNames(),
    categoryNames: deps.data.categoryLabels(),
    counts: deps.data.counts(),
    settings: deps.client.settings(),
    speedLimit: { current: deps.limit.current(), presets: deps.limit.presets() },
    actions,
    pluginActions: plugins(),
    hasPlugins,
  });
}
