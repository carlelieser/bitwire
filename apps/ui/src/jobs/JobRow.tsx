import { FolderOpen, Pause, Play, RotateCcw } from "lucide-solid";
import type { Component } from "solid-js";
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
import { isAvailable, type JobAction } from "./actions";
import { FileIcon, StateIcon } from "./icons";
import type { Row } from "./table";

const ACTION_ICONS: Partial<Record<JobAction, Component<{ size: number; "stroke-width": number }>>> = {
  pause: Pause,
  resume: Play,
  retry: RotateCcw,
  reveal: FolderOpen,
};

/** The row's one action button (FEATURES §5 "Row action button"). */
export function rowAction(row: Row): { action: JobAction; label: string } | undefined {
  switch (viewState(row.job.state)) {
    case "downloading":
    case "queued":
    case "waiting":
      return { action: "pause", label: "Pause" };
    case "paused":
      return { action: "resume", label: "Resume" };
    case "failed":
      return { action: "retry", label: "Retry" };
    case "completed":
      return { action: "reveal", label: "Reveal" };
  }
}

export interface JobRowProps {
  row: Row;
  index: number;
  /** Pixels, from the density setting. */
  height: number;
  isSelected: boolean;
  /** The engine is away: the row action is off. */
  isDimmed: boolean;
  /** Unix seconds, for the Added column. */
  now: number;
  sizeBase: SizeBase;
  onPointer: (event: MouseEvent) => void;
  onContextMenu: (event: MouseEvent) => void;
  onAction: (action: JobAction) => void;
  onActivate: () => void;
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
      style={{ transform: `translateY(${props.index * props.height}px)` }}
      onMouseDown={(event) => props.onPointer(event)}
      onDblClick={() => props.onActivate()}
      onContextMenu={(event) => props.onContextMenu(event)}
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
        <ActionButton row={props.row} isDisabled={props.isDimmed} onAction={props.onAction} />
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
export function ActionButton(props: { row: Row; isTabStop?: boolean; isDisabled?: boolean; onAction: (action: JobAction) => void }) {
  return (
    <Show when={rowAction(props.row)}>
      {(action) => {
        const Icon = ACTION_ICONS[action().action] as Component<{ size: number; "stroke-width": number }>;
        return (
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
            <Icon size={16} stroke-width={1.75} />
          </button>
        );
      }}
    </Show>
  );
}
