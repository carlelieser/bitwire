// The pane beside the job list: one job's tabs, or several jobs' totals
// (FEATURES §5 "Detail pane").

import { Ellipsis } from "lucide-solid";
import { type Accessor, Match, Show, Switch } from "solid-js";

import { reasonOf } from "../engine/errors";
import { InlineAlert, type MenuAnchor, Tabs } from "../components";
import type { EngineApi, ProxyMode } from "../engine/rpc.gen";
import { type JobAction, queueChoices } from "../jobs/actions";
import type { Command } from "../jobs/commands";
import { type SizeBase, splitName, viewState } from "../jobs/format";
import { createStateLine } from "../jobs/stateLine";
import { FileIcon, StateIcon } from "../jobs/icons";
import { boxAnchor } from "../jobs/anchors";
import { ActionButton } from "../jobs/JobRow";
import type { Row } from "../jobs/table";
import { Connections } from "./Connections";
import { Integrity } from "./Integrity";
import { type Layout, MAX_WIDTH, MIN_WIDTH } from "./layout";
import { createDetail } from "./live";
import { LogTab } from "./LogTab";
import { ManyJobs } from "./ManyJobs";
import { Overview } from "./Overview";
import { RequestTab } from "./RequestTab";
import "./detail.css";

const OVERVIEW_MS = 250;
const CONNECTIONS_MS = 500;
const KEY_STEP = 16;

export interface DetailPaneProps {
  api: EngineApi;
  /** The selected jobs; at least one. */
  rows: readonly Row[];
  queueNames: Accessor<ReadonlyMap<string, string>>;
  layout: Layout;
  sizeBase: SizeBase;
  onAction: (action: JobAction, ids: string[], queue?: string) => void;
  /** Opens the settings window at `section`. */
  onOpenSettings?: (section: string) => void;
  proxyMode?: Accessor<ProxyMode | undefined> | undefined;
  /** The engine is away: engine actions show disabled. */
  isDimmed: boolean;
  /** Whether the ⋯ menu has anything to list. */
  hasMenu: boolean;
  /** The ⋯ button: open the job's context menu. */
  onMenu: (anchor: MenuAnchor) => void;
  /** Esc: back to the list. */
  onLeave: () => void;
  attach: (pane: HTMLElement) => void;
}

export function DetailPane(props: DetailPaneProps) {
  const onKeyDown = (event: KeyboardEvent & { currentTarget: HTMLElement }) => {
    // Solid also delivers keys from a sheet opened here, whose Esc is its own.
    if (event.key === "Escape" && event.currentTarget.contains(event.target as Node)) {
      event.preventDefault();
      props.onLeave();
    }
  };
  return (
    <>
      <Divider layout={props.layout} />
      <aside ref={props.attach} class="detail-pane" style={{ width: `${props.layout.width()}px` }} aria-label="Details" tabIndex={-1} onKeyDown={onKeyDown}>
        <Switch>
          <Match when={props.rows.length > 1}>
            <ManyJobs rows={props.rows} queues={queueChoices(props.queueNames())} sizeBase={props.sizeBase} isDisabled={props.isDimmed} onAction={props.onAction} />
          </Match>
          <Match when={props.rows[0]}>{(row) => <OneJob pane={props} row={row()} />}</Match>
        </Switch>
      </aside>
    </>
  );
}

function OneJob(props: { pane: DetailPaneProps; row: Row }) {
  const job = () => props.row.job;
  const layout = props.pane.layout;
  const period = () => (layout.tab() === "overview" ? OVERVIEW_MS : CONNECTIONS_MS);
  const live = createDetail(props.pane.api, job, period);
  const run = (command: Command) => props.pane.onAction(command, [job().id]);
  const overview = () => (
    <Overview
      api={props.pane.api}
      row={props.row}
      detail={live.detail()}
      queueName={props.pane.queueNames().get(job().queue)}
      sizeBase={props.pane.sizeBase}
      isDisabled={props.pane.isDimmed}
      onCommand={run}
      onReveal={() => props.pane.onAction("reveal", [job().id])}
      onOpenSettings={props.pane.onOpenSettings}
      proxyMode={props.pane.proxyMode}
    />
  );
  const connections = () => <Connections detail={isRunning() ? live.detail() : undefined} sizeBase={props.pane.sizeBase} />;
  const isRunning = () => viewState(job().state) === "downloading";
  const integrity = () => <Integrity row={props.row} isDisabled={props.pane.isDimmed} onAdd={() => props.pane.onAction("addChecksum", [job().id])} />;
  const log = () => <LogTab api={props.pane.api} row={props.row} sizeBase={props.pane.sizeBase} isConnected={!props.pane.isDimmed} />;
  const request = () => <RequestTab api={props.pane.api} row={props.row} isConnected={!props.pane.isDimmed} onEdit={() => props.pane.onAction("edit", [job().id])} />;
  const tabs = [
    { value: "overview" as const, label: "Overview", content: overview },
    { value: "connections" as const, label: "Connections", content: connections },
    { value: "integrity" as const, label: "Integrity", content: integrity },
    { value: "log" as const, label: "Log", content: log },
    { value: "request" as const, label: "Request", content: request },
  ];
  return (
    <>
      <Header row={props.row} isDimmed={props.pane.isDimmed} hasMenu={props.pane.hasMenu} onAction={(action) => props.pane.onAction(action, [job().id])} onMenu={props.pane.onMenu} />
      <Show when={live.failure()}>
        {(failure) => <InlineAlert severity="danger">Bitwire couldn't load the details: {reasonOf(failure())}</InlineAlert>}
      </Show>
      <Tabs label="Details" value={layout.tab()} onChange={layout.show} tabs={tabs} />
    </>
  );
}

function Header(props: { row: Row; isDimmed: boolean; hasMenu: boolean; onAction: (action: JobAction) => void; onMenu: (anchor: MenuAnchor) => void }) {
  const job = () => props.row.job;
  const state = createStateLine(job);
  return (
    <header class="detail-header">
      <FileIcon extension={splitName(job().name).extension} size={32} />
      <div class="detail-title">
        <h2 title={job().name}>{job().name}</h2>
        <p class={`tone-${state().tone}`}>
          <StateIcon state={viewState(job().state)} />
          {state().label}
        </p>
      </div>
      <ActionButton row={props.row} isTabStop isDisabled={props.isDimmed} onAction={props.onAction} />
      <button type="button" class="row-action" aria-label="More actions" title="More actions" aria-haspopup="menu" disabled={!props.hasMenu} onClick={(event) => props.onMenu(boxAnchor(event.currentTarget, event.detail === 0))}>
        <Ellipsis size={16} stroke-width={1.75} aria-hidden={true} />
      </button>
    </header>
  );
}

/** Drag, or use the arrow keys, to share the window between list and pane. */
function Divider(props: { layout: Layout }) {
  const onPointerDown = (event: PointerEvent & { currentTarget: HTMLElement }) => {
    const handle = event.currentTarget;
    const pane = handle.nextElementSibling as HTMLElement;
    // A narrow window can draw the pane narrower than its stored width.
    const right = event.clientX + pane.offsetWidth;
    const onMove = (move: PointerEvent) => props.layout.resize(right - move.clientX);
    handle.setPointerCapture(event.pointerId);
    handle.addEventListener("pointermove", onMove);
    handle.addEventListener("lostpointercapture", () => handle.removeEventListener("pointermove", onMove), { once: true });
  };
  const onKeyDown = (event: KeyboardEvent) => {
    const step = { ArrowLeft: KEY_STEP, ArrowRight: -KEY_STEP }[event.key];
    if (step !== undefined) {
      event.preventDefault();
      props.layout.resize(props.layout.width() + step);
    }
  };
  return (
    <div
      class="detail-divider"
      role="separator"
      aria-label="Resize details"
      aria-orientation="vertical"
      aria-valuenow={props.layout.width()}
      aria-valuemin={MIN_WIDTH}
      aria-valuemax={MAX_WIDTH}
      tabIndex={0}
      onPointerDown={onPointerDown}
      onKeyDown={onKeyDown}
    />
  );
}
