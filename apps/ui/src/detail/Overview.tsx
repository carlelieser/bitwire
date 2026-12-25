// The Overview tab: what's wrong, how far it is, and where it goes.

import { createEffect, createResource, createSignal, type JSX, onCleanup, Show } from "solid-js";

import { useCategories } from "../categories/context";
import { keptNote } from "../category/kept";
import { FieldMessage, InlineAlert, ProgressBar } from "../components";
import type { EngineApi, JobView } from "../engine/rpc.gen";
import type { Command } from "../jobs/commands";
import { formatAbsolute, formatEta, formatSize, formatSpeed, percent, secondsLeft, type SizeBase, viewState } from "../jobs/format";
import { shownProgress } from "../jobs/progress";
import type { Row } from "../jobs/table";
import { copier } from "./copy";
import { averageSpeed, FILE_REPLACED, type Fix, isReplacing, problem, REPLACES, resumable, runSeconds, SIGN_IN_SAVED } from "./model";
import { PluginPanels, PluginPauseAlert } from "../plugins/DetailPlugins";
import { SegmentMap } from "./SegmentMap";
import { SignIn } from "../signin/SignIn";
import { UpdateLink } from "./UpdateLink";

const CLOCK_MS = 1000;
/** The settings section an unset manual proxy is mended in, and the key that says who set its mode. */
const PROXIES = "proxies";
const PROXY_MODE = "proxy.mode";

export interface OverviewProps {
  api: EngineApi;
  row: Row;
  /** From `job.get`; absent until the first answer. */
  detail: JobView | undefined;
  queueName: string | undefined;
  sizeBase: SizeBase;
  /** The engine is away. */
  isDisabled: boolean;
  onCommand: (command: Command) => void;
  /** Opens the settings window at `section`. */
  onOpenSettings?: (section: string) => void;
}

export function Overview(props: OverviewProps) {
  const job = () => props.row.job;
  return (
    <div class="detail-sections">
      <PluginPauseAlert
        job={job()}
        isDisabled={props.isDisabled}
        fallback={<ProblemAlert api={props.api} job={job()} sizeBase={props.sizeBase} isDisabled={props.isDisabled} onCommand={props.onCommand} onOpenSettings={props.onOpenSettings} />}
      />
      <Show when={isReplacing(job())}>
        <InlineAlert severity="info">{REPLACES}</InlineAlert>
      </Show>
      <Show when={job().fileReplaced === true}>
        <InlineAlert severity="warning">{FILE_REPLACED}</InlineAlert>
      </Show>
      <Progress row={props.row} sizeBase={props.sizeBase} />
      <Show when={props.detail?.segments}>
        {(segments) => <SegmentMap segments={segments()} connections={props.detail?.connections ?? []} sizeBase={props.sizeBase} />}
      </Show>
      <Details job={job()} queueName={props.queueName} />
      <PluginPanels job={job()} sizeBase={props.sizeBase} />
    </div>
  );
}

interface ProblemAlertProps {
  api: EngineApi;
  job: JobView;
  sizeBase: SizeBase;
  isDisabled: boolean;
  onCommand: (command: Command) => void;
  onOpenSettings?: (section: string) => void;
}

/** Whether the policy sets `proxy.mode`, read for a job that would use a manual proxy with no host or port (P-130); a failed read is taken as no. */
function createProxyModeByPolicy(props: ProblemAlertProps) {
  const notSet = () => (props.job.error?.detail === "proxy_not_set" ? props.job.id : undefined);
  const [layer] = createResource(notSet, () => props.api.settingsGet().then((view) => view.sources?.[PROXY_MODE]?.layer, () => undefined));
  return () => layer() === "policy";
}

function ProblemAlert(props: ProblemAlertProps) {
  const [isUpdating, setUpdating] = createSignal(false);
  const [isSigningIn, setSigningIn] = createSignal(false);
  // The job whose sign-in the sheet saved without restarting it, until it fails no more.
  const [savedFor, setSavedFor] = createSignal<string>();
  createEffect(() => props.job.state !== "failed" && setSavedFor(undefined));
  const isProxyModeByPolicy = createProxyModeByPolicy(props);
  const shown = () => (savedFor() === props.job.id ? SIGN_IN_SAVED : problem(props.job, props.sizeBase, { isProxyModeByPolicy: isProxyModeByPolicy() }));
  const closeSignIn = (isSaved: boolean) => {
    setSigningIn(false);
    setSavedFor(isSaved ? props.job.id : undefined);
  };
  const open = (does: "updateLink" | "signIn") => (does === "updateLink" ? setUpdating(true) : setSigningIn(true));
  const fix = (does: Fix) => {
    if (does === "proxySettings") {
      return props.onOpenSettings?.(PROXIES);
    }
    return does === "updateLink" || does === "signIn" ? open(does) : props.onCommand(does);
  };
  const action = () => {
    const found = shown()?.action;
    return found === undefined ? undefined : { label: found.label, isDisabled: props.isDisabled, onClick: () => void fix(found.does) };
  };
  return (
    <>
      <Show when={shown()}>
        {(found) => (
          <InlineAlert severity="danger" action={action()}>
            {found().text}
          </InlineAlert>
        )}
      </Show>
      <Show when={isUpdating()}>
        <UpdateLink api={props.api} jobId={props.job.id} onClose={() => setUpdating(false)} />
      </Show>
      <Show when={isSigningIn()}>
        <SignIn api={props.api} job={props.job} onClose={closeSignIn} />
      </Show>
    </>
  );
}

function Progress(props: { row: Row; sizeBase: SizeBase }) {
  const job = () => props.row.job;
  const done = () => percent(job());
  const shown = () => shownProgress(props.row, props.sizeBase);
  const amount = () => {
    if (job().state === "verifying") {
      return shown().label;
    }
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
        <ProgressBar label={`${job().name} progress`} value={shown().value} />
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
      <Show when={props.job.directory}>{(directory) => <Folder job={props.job} directory={directory()} />}</Show>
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

/** The job's folder, and why it is there when category sorting left it out of its category's (P-40). */
function Folder(props: { job: JobView; directory: string }) {
  const categories = useCategories();
  return (
    <Item label="Folder">
      {props.directory}
      <Show when={props.job.folderKept}>{(kept) => <FieldMessage id={`folder-kept-${props.job.id}`} severity="info" text={keptNote(kept().category, categories().items)} />}</Show>
    </Item>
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

const copyText = copier();

function CopyButton(props: { text: string }) {
  return (
    <button type="button" class="bw-link-button" onClick={() => void copyText(props.text, "URL")}>
      Copy
    </button>
  );
}
