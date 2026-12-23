// The job list for the selected sidebar view: title, the list or its empty
// state, and job commands.

import { onCleanup } from "solid-js";

import { createDesktopAlerts } from "../alerts/desktopAlerts";
import { DropHint } from "../add/DropHint";
import { usePlugins } from "../plugins/context";
import { createAddFlow } from "../add/flow";
import { CategoriesProvider } from "../categories/context";
import { toasts } from "../components";
import type { JobView } from "../engine/rpc.gen";
import type { EngineTransport } from "../engine/transport";
import type { SpeedLimit } from "../limits/speedLimit";
import type { SidebarState } from "../sidebar/state";
import type { Shell } from "../shell";
import { createPaletteContext } from "../palette/context";
import { PaletteHost } from "../palette/PaletteHost";
import type { ClientSettingsStore } from "../settings/client";
import { entryIds, type JobAction, menuGroups, queueChoices } from "./actions";
import { createJobsData } from "./data";
import { sizeBase } from "./format";
import { actionRunner, createDialogs, oncePlaced, whileConnected } from "./hooks";
import { ListAndDetails } from "./ListAndDetails";
import { ListTop } from "./ListTop";
import { JobSheets } from "./JobSheets";
import { createReveal } from "./reveal";
import { createSelected, type SelectedJobs } from "./selected";
import { createWithRows, type WithRows } from "./selectedRows";
import type { Row } from "./table";
import type { RowMoves } from "./rowDrag";
import { canReorder } from "./rowOrder";
import { sendMove } from "./runners";
import { createJobList, type ListInput } from "./listLive";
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
  onRestartEngine: () => void;
  isDimmed: () => boolean;
  /** What the person set on the list: search, filters, sort, selection; the window keeps it across the engine's restarts. */
  listInput: ListInput;
}

/** The job actions and their questions, over the rows the list's window read, the table's for one it let go. */
function createJobActions(props: JobsViewProps, data: ReturnType<typeof createJobsData>, search: ReturnType<typeof createJobList>) {
  const { api, table } = data;
  const listed = { row: (id: string) => search.window.row(id) ?? table.row(id), isOutside: (id: string) => search.window.rows.isOutside(id) };
  const withRows = createWithRows(api, (id) => search.window.row(id));
  const dialogs = createDialogs(api, table, { revision: data.refresh.revision, jobs: { withRows, isOutside: listed.isOutside } });
  const onAction = oncePlaced(search.window, whileConnected(props.isDimmed, actionRunner(api, props.shell, dialogs.handlers)), search.clearLetGo);
  const reorder: RowMoves = {
    isAllowed: () => (data.refresh.revision(), canReorder({ view: props.sidebar.view(), sort: search.sort(), isDimmed: props.isDimmed(), isSearching: search.isActive() })),
    move: (params) => void sendMove(api, params),
  };
  return { listed, withRows, dialogs, onAction, reorder };
}

/** The palette's Selection items: they act on every selected job, as the context menu's do. */
function paletteSelection(props: JobsViewProps, data: ReturnType<typeof createJobsData>, run: { withRows: WithRows; onAction: (action: JobAction, ids: string[], queue?: string) => void; chosen: SelectedJobs }) {
  const groups = (rows: readonly Row[]) => menuGroups(rows, props.isDimmed(), queueChoices(data.queueNames()));
  return (action: JobAction, queue?: string) => run.withRows([...run.chosen.selection().selected], (rows) => run.onAction(action, entryIds(groups(rows), { action, queue }), queue));
}

export function JobsView(props: JobsViewProps) {
  const data = createJobsData(props.transport, props.sidebar);
  const { api, table } = data;
  const search = createJobList(data, { input: props.listInput, isDimmed: props.isDimmed, view: props.sidebar.view });
  const isMac = /mac/i.test(navigator.platform);
  const base = sizeBase(navigator.platform);
  const findJob = (input: string) => table.withInput(input)?.job;
  const { session: adder, route, isDropOver } = createAddFlow({ api, shell: props.shell, findJob, isMac, isSkipping: props.skipAddDialog });
  const reveal = createReveal(props.sidebar, table);
  const added = (jobs: JobView[], notice: string | undefined) => {
    adder.close();
    reveal.showJobs(jobs);
    if (notice !== undefined) {
      toasts.show({ message: notice });
    }
  };
  const onAdd = (queue?: string) => adder.open("", queue);
  onCleanup(props.shell.onShowJob(reveal.showId));
  onCleanup(usePlugins()?.runner.onReveal(reveal.showId) ?? (() => undefined));
  onCleanup(props.shell.onShowJobs(reveal.showIds));
  createDesktopAlerts({ shell: props.shell, add: (text) => void route(text) });
  const { listed, withRows, dialogs, onAction, reorder } = createJobActions(props, data, search);
  const chosen = createSelected(listed.row, data.refresh, props.listInput);
  const focus = createSearchFocus(search, chosen);
  const searchDownloads = (text: string) => (search.change(text), focus.focusField());
  const window = { selectionAction: paletteSelection(props, data, { withRows, onAction, chosen }), showJob: reveal.showId, showView: props.sidebar.select, add: (text: string) => adder.open(text), searchDownloads, restartEngine: props.onRestartEngine };
  const palette = createPaletteContext({ api, shell: props.shell, client: props.client, limit: props.limit, window, data, chosen, isDimmed: props.isDimmed, isMac });
  const list = { list: search, chosen, withRows, reorder, searchKey: search.query, isBusy: () => search.isReading() || withRows.isReading(), attachGrid: focus.attachGrid, api, table, refresh: data.refresh, queueNames: data.queueNames, reveal: reveal.ids, sizeBase: base, isMac, onAction, isDimmed: props.isDimmed, view: props.sidebar.view };
  return (
    <>
      <ListAndDetails {...list} rowHeight={props.rowHeight}>
        <ListTop data={data} search={search} focus={focus} view={props.sidebar.view()} isMac={isMac} onAdd={onAdd} onResumeAll={() => onAction("resume", data.pausedIds())} />
      </ListAndDetails>
      <DropHint isOver={isDropOver} />
      <PaletteHost context={palette} />
      <CategoriesProvider value={data.liveCategories}>
        <JobSheets api={api} transport={props.transport} shell={props.shell} dialogs={dialogs} adder={adder} queueNames={data.queueNames} findJob={findJob} onAdded={added} sizeBase={base} isMac={isMac} />
      </CategoriesProvider>
    </>
  );
}
