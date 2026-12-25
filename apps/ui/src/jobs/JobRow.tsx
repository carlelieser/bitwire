import { FolderOpen, GripVertical, Pause, Play, RotateCcw } from "lucide-solid";
import type { Component } from "solid-js";
import { For, Show } from "solid-js";
import { Dynamic } from "solid-js/web";

import { ProgressBar } from "../components";
import {
  formatAbsolute,
  formatAdded,
  formatConnections,
  formatEta,
  formatSize,
  formatSpeed,
  type SizeBase,
  secondsLeft,
  splitName,
  viewState,
} from "./format";
import { isAvailable, type JobAction } from "./actions";
import { rowAction } from "./rowAction";
import { checksumStatusLabel, listChecksumStatus } from "./checksumStatus";
import { type ColumnKey, PROGRESS_ROOM_FOR_PERCENT, STATE_ROOM_FOR_ACTION } from "./columns";
import { FileIcon, StateIcon } from "./icons";
import { shownProgress } from "./progress";
import { createStateLine } from "./stateLine";
import type { Row } from "./table";
import type { ChecksumView } from "../engine/rpc.gen";

const ACTION_ICONS: Partial<Record<JobAction, Component<{ size: number; "stroke-width": number }>>> = {
  pause: Pause,
  resume: Play,
  retry: RotateCcw,
  reveal: FolderOpen,
};

export interface JobRowProps {
  row: Row;
  /** The columns shown, in order. */
  columns: readonly ColumnKey[];
  /** Pixels a shown column has once fitted to the list; Infinity before the list is measured. */
  widthOf: (key: ColumnKey) => number;
  index: number;
  /** Pixels, from the density setting. */
  height: number;
  isSelected: boolean;
  /** Selected and no longer in the view: kept on screen, dimmed, until deselected. */
  isOutside: boolean;
  /** The engine is away: the row action is off. */
  isDimmed: boolean;
  /** Unix seconds, for the Added column. */
  now: number;
  sizeBase: SizeBase;
  onPointer: (event: MouseEvent) => void;
  /** Present while the row can be dragged to a new place; the handle shows then. */
  onDragStart?: (event: PointerEvent) => void;
  /** Among the rows being dragged. */
  isDragged?: boolean;
  onContextMenu: (event: MouseEvent) => void;
  onAction: (action: JobAction) => void;
  onActivate: () => void;
}

type CellProps = Pick<JobRowProps, "row" | "now" | "sizeBase" | "isDimmed" | "onAction" | "onDragStart" | "widthOf">;

const CELLS: Record<ColumnKey, Component<CellProps>> = {
  name: (props) => <NameCell name={props.row.job.name} onDragStart={props.onDragStart} />,
  size: (props) => (
    <div class="cell numeric end" role="gridcell">
      {formatSize(props.row.job.totalBytes, props.sizeBase)}
    </div>
  ),
  progress: (props) => <ProgressCell row={props.row} sizeBase={props.sizeBase} hasRoomForPercent={props.widthOf("progress") >= PROGRESS_ROOM_FOR_PERCENT} />,
  speed: (props) => (
    <div class="cell numeric end" role="gridcell">
      {isDownloading(props.row) && props.row.speed > 0 ? formatSpeed(props.row.speed, props.sizeBase) : ""}
    </div>
  ),
  eta: (props) => (
    <div class="cell numeric end" role="gridcell">
      {formatEta(isDownloading(props.row) ? secondsLeft(props.row.job, props.row.speed) : undefined)}
    </div>
  ),
  connections: (props) => (
    <div class="cell numeric end" role="gridcell">
      {formatConnections(isDownloading(props.row) ? props.row.connections : 0)}
    </div>
  ),
  checksum: (props) => <ChecksumCell checksums={props.row.job.checksums} />,
  state: (props) => <StateCell {...props} />,
  added: (props) => (
    <div class="cell added" role="gridcell" title={formatAbsolute(props.row.job.createdAt)}>
      {formatAdded(props.row.job.createdAt, props.now)}
    </div>
  ),
};

function isDownloading(row: Row): boolean {
  return viewState(row.job.state) === "downloading";
}

/** A mismatch is in the danger color, with its word (DESIGN §2). */
function ChecksumCell(props: { checksums: readonly ChecksumView[] | undefined }) {
  const status = () => listChecksumStatus(props.checksums);
  return (
    <div class="cell checksum" role="gridcell" data-checksum={status()}>
      {checksumStatusLabel(status())}
    </div>
  );
}

/** The state's word and its detail after " · ": the word is never cut, the detail is cut or goes when the column is narrow (P-167); the whole line stays in the tooltip and the cell's text. The action button shows only with room for it beside them (P-173). */
function StateCell(props: CellProps) {
  const state = createStateLine(() => props.row.job);
  const parts = () => splitStateLine(state().label);
  return (
    <div class={`cell state tone-${state().tone}`} role="gridcell">
      <StateIcon state={viewState(props.row.job.state)} />
      <span class="label" title={state().label}>
        <span class="state-word">{parts().word}</span>
        <Show when={parts().detail}>{(detail) => <span class="state-detail">{`\u00a0· ${detail()}`}</span>}</Show>
      </span>
      <Show when={props.widthOf("state") >= STATE_ROOM_FOR_ACTION}>
        <ActionButton row={props.row} isDisabled={props.isDimmed} onAction={props.onAction} />
      </Show>
    </div>
  );
}

function splitStateLine(line: string): { word: string; detail: string | undefined } {
  const at = line.indexOf(" · ");
  return at < 0 ? { word: line, detail: undefined } : { word: line.slice(0, at), detail: line.slice(at + 3) };
}

export function JobRow(props: JobRowProps) {
  return (
    <div
      id={`job-${props.row.job.id}`}
      class="job-row"
      role="row"
      aria-rowindex={props.index + 2}
      aria-selected={props.isSelected}
      data-outside={props.isOutside ? "" : undefined}
      data-dragged={props.isDragged === true ? "" : undefined}
      style={{ transform: `translateY(${props.index * props.height}px)` }}
      onMouseDown={(event) => props.onPointer(event)}
      onDblClick={() => props.onActivate()}
      onContextMenu={(event) => props.onContextMenu(event)}
    >
      <For each={props.columns}>
        {(key) => <Dynamic component={CELLS[key]} row={props.row} now={props.now} sizeBase={props.sizeBase} isDimmed={props.isDimmed} onAction={props.onAction} onDragStart={props.onDragStart} widthOf={props.widthOf} />}
      </For>
    </div>
  );
}

/** The name truncates in the middle: the stem shortens, the extension stays. */
function NameCell(props: { name: string; onDragStart: ((event: PointerEvent) => void) | undefined }) {
  const parts = () => splitName(props.name);
  return (
    <div class="cell name" role="gridcell" title={props.name}>
      <Show when={props.onDragStart}>
        {(start) => (
          <span class="drag-handle" aria-hidden={true} onPointerDown={(event) => start()(event)} onMouseDown={(event) => event.stopPropagation()}>
            <GripVertical size={14} stroke-width={1.75} />
          </span>
        )}
      </Show>
      <FileIcon extension={parts().extension} />
      <span class="file-name">
        <span class="stem">{parts().stem}</span>
        <span class="extension">{parts().extension}</span>
      </span>
    </div>
  );
}

/** Without a known size the bar is indeterminate and the label shows bytes so far. Too narrow for both, the bar is shown alone (P-167). */
function ProgressCell(props: { row: Row; sizeBase: SizeBase; hasRoomForPercent: boolean }) {
  const shown = () => shownProgress(props.row, props.sizeBase);
  return (
    <div class="cell progress" role="gridcell">
      <ProgressBar label={`${props.row.job.name} progress`} value={shown().value} />
      <Show when={props.hasRoomForPercent}>
        <span class="numeric">{shown().label}</span>
      </Show>
    </div>
  );
}

/** In the grid, Space does its work, so it is a tab stop only elsewhere. */
export function ActionButton(props: { row: Row; isTabStop?: boolean; isDisabled?: boolean; onAction: (action: JobAction) => void }) {
  return (
    <Show when={rowAction(props.row)}>
      {(action) => (
        <button
          type="button"
          class="row-action"
          aria-label={action().label}
          title={action().label}
          disabled={!isAvailable(action().action, props.isDisabled === true)}
          tabIndex={props.isTabStop ? 0 : -1}
          onMouseDown={(event) => event.stopPropagation()}
          onClick={() => props.onAction(action().action)}
        >
          <Dynamic component={ACTION_ICONS[action().action]} size={16} stroke-width={1.75} />
        </button>
      )}
    </Show>
  );
}
