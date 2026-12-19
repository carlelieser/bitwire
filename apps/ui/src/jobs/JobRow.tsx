import { Pause, Play, RotateCcw } from "lucide-solid";
import { Show } from "solid-js";

import { ProgressBar } from "../components";
import {
  formatAbsolute,
  formatAdded,
  formatEta,
  formatSize,
  formatSpeed,
  percent,
  type SizeBase,
  secondsLeft,
  splitName,
  stateText,
  viewState,
} from "./format";
import type { Command } from "./commands";
import { FileIcon, StateIcon } from "./icons";
import type { Row } from "./table";



/** `row-comfortable`; compact density arrives with Settings. */
export const ROW_HEIGHT = 36;

/** The row's one action button (FEATURES §5 "Row action button"). */
export function rowAction(row: Row): { command: Command; label: string } | undefined {
  switch (viewState(row.job.state)) {
    case "downloading":
    case "queued":
    case "waiting":
      return { command: "pause", label: "Pause" };
    case "paused":
      return { command: "resume", label: "Resume" };
    case "failed":
      return { command: "retry", label: "Retry" };
    default:
      return undefined;
  }
}

export interface JobRowProps {
  row: Row;
  index: number;
  isSelected: boolean;
  /** Unix seconds, for the Added column. */
  now: number;
  sizeBase: SizeBase;
  onPointer: (event: MouseEvent) => void;
  onAction: (command: Command) => void;
}

export function JobRow(props: JobRowProps) {
  const job = () => props.row.job;
  const isDownloading = () => viewState(job().state) === "downloading";
  const state = () => stateText(job());
  return (
    <div
      id={`job-${job().id}`}
      class="job-row"
      role="row"
      aria-rowindex={props.index + 2}
      aria-selected={props.isSelected}
      style={{ transform: `translateY(${props.index * ROW_HEIGHT}px)` }}
      onMouseDown={(event) => props.onPointer(event)}
    >
      <NameCell name={job().name} />
      <div class="cell numeric end" role="gridcell">
        {formatSize(job().totalBytes, props.sizeBase)}
      </div>
      <ProgressCell job={job()} sizeBase={props.sizeBase} />
      <div class="cell numeric end" role="gridcell">
        {isDownloading() && props.row.speed > 0 ? formatSpeed(props.row.speed, props.sizeBase) : ""}
      </div>
      <div class="cell numeric end" role="gridcell">
        {formatEta(isDownloading() ? secondsLeft(job(), props.row.speed) : undefined)}
      </div>
      <div class={`cell state tone-${state().tone}`} role="gridcell">
        <StateIcon state={viewState(job().state)} />
        <span class="label">{state().label}</span>
        <ActionButton row={props.row} onAction={props.onAction} />
      </div>
      <div class="cell added" role="gridcell" title={formatAbsolute(job().createdAt)}>
        {formatAdded(job().createdAt, props.now)}
      </div>
    </div>
  );
}

/** The name truncates in the middle: the stem shortens, the extension stays. */
function NameCell(props: { name: string }) {
  const parts = () => splitName(props.name);
  return (
    <div class="cell name" role="gridcell" title={props.name}>
      <FileIcon extension={parts().extension} />
      <span class="file-name">
        <span class="stem">{parts().stem}</span>
        <span class="extension">{parts().extension}</span>
      </span>
    </div>
  );
}

/** Without a known size the bar is indeterminate and the label shows bytes so far. */
function ProgressCell(props: { job: Row["job"]; sizeBase: SizeBase }) {
  const done = () => percent(props.job);
  return (
    <div class="cell progress" role="gridcell">
      <ProgressBar label={`${props.job.name} progress`} value={done()} />
      <span class="numeric">{done() === undefined ? formatSize(props.job.completedBytes, props.sizeBase) : `${done()}%`}</span>
    </div>
  );
}

/** In the grid, Space does its work, so it is a tab stop only elsewhere. */
export function ActionButton(props: { row: Row; isTabStop?: boolean; onAction: (command: Command) => void }) {
  return (
    <Show when={rowAction(props.row)}>
      {(action) => (
        <button
          type="button"
          class="row-action"
          aria-label={action().label}
          title={action().label}
          tabIndex={props.isTabStop ? 0 : -1}
          onMouseDown={(event) => event.stopPropagation()}
          onClick={() => props.onAction(action().command)}
        >
          <Show when={action().label === "Pause"} fallback={action().label === "Retry" ? <RotateCcw size={16} stroke-width={1.75} /> : <Play size={16} stroke-width={1.75} />}>
            <Pause size={16} stroke-width={1.75} />
          </Show>
        </button>
      )}
    </Show>
  );
}
