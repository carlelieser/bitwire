// What the palette reads from the job view, gathered once.

import { menuGroups, queueChoices } from "../jobs/actions";
import type { JobsData } from "../jobs/data";
import type { SpeedLimit } from "../limits/speedLimit";
import type { SelectedJobs } from "../jobs/selected";
import type { ClientSettingsStore } from "../settings/client";
import { type ActionDeps, paletteActions } from "./actions";
import type { PaletteContext } from "./commands";

export interface ContextDeps extends ActionDeps {
  data: Pick<JobsData, "table" | "counts" | "queueNames" | "categoryLabels">;
  chosen: Pick<SelectedJobs, "selected">;
  isDimmed: () => boolean;
  isMac: boolean;
  client: Pick<ClientSettingsStore, "settings" | "patch">;
  limit: Pick<SpeedLimit, "current" | "presets">;
}

/** Read when the palette opens and as it changes, so it always reflects the list now. */
export function createPaletteContext(deps: ContextDeps): () => PaletteContext {
  const actions = paletteActions(deps);
  return () => ({
    isDimmed: deps.isDimmed(),
    isMac: deps.isMac,
    selection: menuGroups(deps.chosen.selected(), deps.isDimmed(), queueChoices(deps.data.queueNames())),
    queueNames: deps.data.queueNames(),
    categoryNames: deps.data.categoryLabels(),
    counts: deps.data.counts(),
    jobs: () => deps.data.table.jobs(),
    settings: deps.client.settings(),
    speedLimit: { current: deps.limit.current(), presets: deps.limit.presets() },
    actions,
  });
}
