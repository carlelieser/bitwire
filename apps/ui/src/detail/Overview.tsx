// The Overview tab: what's wrong, how far it is, and where it goes.

import { createSignal, type JSX, onCleanup, Show } from "solid-js";

import { InlineAlert, ProgressBar } from "../components";
import type { EngineApi, JobView } from "../engine/rpc.gen";
import type { Command } from "../jobs/commands";
import { formatAbsolute, formatEta, formatSize, formatSpeed, percent, secondsLeft, type SizeBase, viewState } from "../jobs/format";
import type { Row } from "../jobs/table";
import { averageSpeed, problem, resumable, runSeconds } from "./model";
import { SegmentMap } from "./SegmentMap";
import { UpdateLink } from "./UpdateLink";

const COPIED_MS = 2000;
const CLOCK_MS = 1000;

export interface OverviewProps {
  api: EngineApi;
  row: Row;
  /** From `job.get`; absent until the first answer. */
  detail: JobView | undefined;
  queueName: string | undefined;
  sizeBase: SizeBase;
  onCommand: (command: Command) => void;
}

export function Overview(props: OverviewProps) {
  const job = () => props.row.job;
  return (
    <div class="detail-sections">
      <ProblemAlert api={props.api} job={job()} onCommand={props.onCommand} />
      <Progress row={props.row} sizeBase={props.sizeBase} />
      <Show when={props.detail?.segments}>
        {(segments) => <SegmentMap segments={segments()} connections={props.detail?.connections ?? []} sizeBase={props.sizeBase} />}
      </Show>
      <Details job={job()} queueName={props.queueName} />
    </div>
  );
}

function ProblemAlert(props: { api: EngineApi; job: JobView; onCommand: (command: Command) => void }) {
  const [isUpdating, setUpdating] = createSignal(false);
  const action = () => {
    const fix = problem(props.job)?.action;
    if (fix === undefined) {
      return undefined;
    }
    const { label, does } = fix;
    return { label, onClick: () => (does === "updateLink" ? setUpdating(true) : props.onCommand(does)) };
  };
  return (
    <>
      <Show when={problem(props.job)}>
        {(found) => (
          <InlineAlert severity="danger" action={action()}>
            {found().text}
          </InlineAlert>
        )}
      </Show>
      <Show when={isUpdating()}>
        <UpdateLink api={props.api} jobId={props.job.id} onClose={() => setUpdating(false)} />
      </Show>
    </>
  );
}

function Progress(props: { row: Row; sizeBase: SizeBase }) {
  const job = () => props.row.job;
  const done = () => percent(job());
  const amount = () => {
    const completed = formatSize(job().completedBytes, props.sizeBase);
    return job().totalBytes === undefined ? completed : `${completed} of ${formatSize(job().totalBytes, props.sizeBase)} · ${done() ?? 100}%`;
  };
  const isRunning = () => viewState(job().state) === "downloading";
  const isMoving = () => isRunning() && props.row.speed > 0;
  /** Without a size the bar only animates, which a stopped job shouldn't. */
  const hasBar = () => job().state !== "complete" && (done() !== undefined || isRunning());
  const pace = () => {
    const left = secondsLeft(job(), props.row.speed);
    const speed = formatSpeed(props.row.speed, props.sizeBase);
    return left === undefined ? speed : `${speed} · ${formatEta(left)} left`;
  };
  return (
    <section aria-label="Progress">
      <Show when={hasBar()}>
        <ProgressBar label={`${job().name} progress`} value={done()} />
      </Show>
      <p class="detail-progress numeric">
        <span>{amount()}</span>
        <Show when={isMoving()}>
          <span>{pace()}</span>
        </Show>
      </p>
      <RunTime job={job()} sizeBase={props.sizeBase} />
    </section>
  );
}

/** Elapsed time while running; total time and average speed once complete. */
function RunTime(props: { job: JobView; sizeBase: SizeBase }) {
  const [now, setNow] = createSignal(Date.now() / 1000);
  const timer = setInterval(() => setNow(Date.now() / 1000), CLOCK_MS);
  onCleanup(() => clearInterval(timer));
  const text = () => {
    if (props.job.state === "complete") {
      const average = formatSpeed(averageSpeed(props.job), props.sizeBase);
      return `Took ${formatEta(props.job.elapsedSeconds ?? 0)} · ${average} average`;
    }
    const isRunning = viewState(props.job.state) === "downloading";
    return isRunning ? `Elapsed ${formatEta(runSeconds(props.job, now()))}` : undefined;
  };
  return (
    <Show when={text()}>
      {(line) => <p class="detail-progress numeric">{line()}</p>}
    </Show>
  );
}

function Details(props: { job: JobView; queueName: string | undefined }) {
  return (
    <dl class="detail-list">
      <Show when={props.job.directory}>{(directory) => <Item label="Folder">{directory()}</Item>}</Show>
      <Item label="URL">
        {props.job.input} <CopyButton text={props.job.input} />
      </Item>
      <Show when={props.queueName}>{(name) => <Item label="Queue">{name()}</Item>}</Show>
      <Item label="Added">{formatAbsolute(props.job.createdAt)}</Item>
      <Show when={props.job.completedAt}>{(at) => <Item label="Completed">{formatAbsolute(at())}</Item>}</Show>
      <Show when={props.job.mime}>{(mime) => <Item label="Type">{mime()}</Item>}</Show>
      <Show when={resumable(props.job)}>{(answer) => <Item label="Resumable">{answer()}</Item>}</Show>
    </dl>
  );
}

function Item(props: { label: string; children: JSX.Element }) {
  return (
    <>
      <dt>{props.label}</dt>
      <dd>{props.children}</dd>
    </>
  );
}

/** Says what happened in place, then offers to copy again. */
function CopyButton(props: { text: string }) {
  const [label, setLabel] = createSignal("Copy");
  let timer: ReturnType<typeof setTimeout> | undefined;
  onCleanup(() => clearTimeout(timer));
  const say = (text: string) => {
    setLabel(text);
    clearTimeout(timer);
    timer = setTimeout(() => setLabel("Copy"), COPIED_MS);
  };
  const copy = () =>
    navigator.clipboard.writeText(props.text).then(
      () => say("Copied"),
      () => say("Couldn't copy"),
    );
  return (
    <button type="button" class="bw-link-button" aria-live="polite" onClick={() => void copy()}>
      {label()}
    </button>
  );
}
