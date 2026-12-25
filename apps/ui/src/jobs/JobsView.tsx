// The job list for the selected sidebar view: title, the list or its empty
// state, and job commands.

import { type Accessor, onCleanup, type Signal } from "solid-js";

import { createDesktopAlerts } from "../alerts/desktopAlerts";
import { DropHint } from "../add/DropHint";
import { usePlugins } from "../plugins/context";
import { createAddFlow } from "../add/flow";
import { CategoriesProvider } from "../categories/context";
import { toasts } from "../components";
import { reasonOf } from "../engine/errors";
import type { AddedJobs } from "../add/submit";
import type { ProxyMode } from "../engine/rpc.gen";
import type { Scheduler } from "../engine/scheduler";
import type { EngineTransport } from "../engine/transport";
import type { SpeedLimit } from "../limits/speedLimit";
import type { SidebarState } from "../sidebar/state";
import type { Shell } from "../shell";
import { createPaletteContext } from "../palette/context";
import { PaletteHost } from "../palette/PaletteHost";
import type { ClientSettingsStore } from "../settings/client";
import { createJobsData } from "./data";
import { sizeBase } from "./format";
import { actionRunner, createDialogs, whileConnected } from "./hooks";
import { ListAndDetails } from "./ListAndDetails";
import { ListTop } from "./ListTop";
import { JobSheets } from "./JobSheets";
import { resumeAllRunner } from "./failure";
import { createReveal } from "./reveal";
import { createSelected } from "./selected";
import type { Selection } from "./selection";
import type { RowMoves } from "./rowDrag";
import { canReorder } from "./rowOrder";
import { sendMove } from "./runners";
import { createJobSearch, type SearchInput } from "./searchLive";
import { createSearchFocus } from "./searchFocus";
import "./joblist.css";
import "./listtitle.css";

export interface JobsViewProps {
  transport: EngineTransport;
  shell: Shell;
  sidebar: SidebarState;
  rowHeight: number;
  /** *Skip the add dialog* is on. */
  skipAddDialog: () => boolean;
  client: ClientSettingsStore;
  limit: SpeedLimit;
  /** The engine's `proxy.mode` now; `undefined` until it is read. */
  proxyMode?: Accessor<ProxyMode | undefined>;
  onRestartEngine: () => void;
  isDimmed: () => boolean;
  /** What the search field holds; the window keeps it across the engine's restarts. */
  searchInput: SearchInput;
  scheduler: Scheduler;
  /** The selection the window keeps, if it does. */
  selection?: Signal<Selection>;
}

export function JobsView(props: JobsViewProps) {
  const data = createJobsData(props.transport, props.sidebar, { isConnected: () => !props.isDimmed(), scheduler: props.scheduler });
  const { api, table } = data;
  const search = createJobSearch(data, { input: props.searchInput, isDimmed: props.isDimmed, view: props.sidebar.view });
  const isMac = /mac/i.test(navigator.platform);
  const base = sizeBase(navigator.platform);
  const { session: adder, route, isDropOver } = createAddFlow({ api, shell: props.shell, isMac, isSkipping: props.skipAddDialog });
  const reveal = createReveal(props.sidebar, api);
  const added = ({ ids, jobs }: AddedJobs, notice: string | undefined) => {
    adder.close();
    if (jobs.length === ids.length) {
      reveal.showJobs(jobs);
    } else {
      reveal.showIds(ids);
    }
    if (notice !== undefined) {
      toasts.show({ message: notice });
    }
  };
  const onAdd = (queue?: string) => adder.open("", queue);
  onCleanup(props.shell.onShowJob(reveal.showId));
  onCleanup(usePlugins()?.runner.onReveal(reveal.showId) ?? (() => undefined));
  onCleanup(props.shell.onShowJobs(reveal.showIds));
  createDesktopAlerts({ shell: props.shell, add: (text) => void route(text) });
  const dialogs = createDialogs({ api, transport: props.transport, table, shell: props.shell, isDimmed: props.isDimmed });
  const onAction = whileConnected(props.isDimmed, actionRunner(api, dialogs.handlers));
  const resumeAll = () => (props.isDimmed() ? undefined : resumeAllRunner(api)());
  const reorder: RowMoves = {
    isAllowed: () => (data.refresh.revision(), canReorder({ view: props.sidebar.view(), sort: table.sort, isDimmed: props.isDimmed(), isSearching: search.isActive() })),
    move: (params) => void sendMove(api, params, { nameOf: dialogs.handlers.nameOf }),
  };
  const chosen = createSelected(table, data.refresh, props.selection);
  const focus = createSearchFocus(table, chosen, search);
  const searchDownloads = (text: string) => (search.change(text), focus.focusField());
  const window = { jobAction: onAction, showJob: reveal.showId, showView: props.sidebar.select, add: (text: string) => adder.open(text), searchDownloads, restartEngine: props.onRestartEngine };
  const palette = createPaletteContext({ api, shell: props.shell, client: props.client, limit: props.limit, window, data, chosen, isDimmed: props.isDimmed, isMac });
  const onOpenSettings = (section: string) => void props.shell.openSettings(section, "menu").catch((error: unknown) => toasts.show({ message: reasonOf(error) }));
  const list = { chosen, reorder, searchKey: search.query, isBusy: search.isReading, attachGrid: focus.attachGrid, api, table, refresh: data.refresh, isLoaded: data.isLoaded, queueNames: data.queueNames, reveal: reveal.ids, sizeBase: base, isMac, onAction, onOpenSettings, proxyMode: props.proxyMode, isDimmed: props.isDimmed, view: props.sidebar.view };
  return (
    <CategoriesProvider value={data.liveCategories}>
      <ListAndDetails {...list} rowHeight={props.rowHeight}>
        <ListTop data={data} search={search} focus={focus} view={props.sidebar.view()} isMac={isMac} onAdd={onAdd} onResumeAll={resumeAll} />
      </ListAndDetails>
      <DropHint isOver={isDropOver} />
      <PaletteHost context={palette} />
      <JobSheets api={api} transport={props.transport} shell={props.shell} dialogs={dialogs} adder={adder} queueNames={data.queueNames} onAdded={added} sizeBase={base} isMac={isMac} focusList={focus.focusGrid} />
    </CategoriesProvider>
  );
}
