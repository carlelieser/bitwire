// The Overview tab: what's wrong, how far it is, and where it goes.

import { type Accessor, createEffect, createResource, createSignal, onCleanup, Show } from "solid-js";

import { InlineAlert, ProgressBar, Prose } from "../components";
import type { EngineApi, JobView, ProxyMode } from "../engine/rpc.gen";
import type { Command } from "../jobs/commands";
import { formatEta, formatSize, formatSpeed, percent, secondsLeft, type SizeBase, viewState } from "../jobs/format";
import { shownProgress } from "../jobs/progress";
import type { Row } from "../jobs/table";
import { Details } from "./Details";
import { averageSpeed, FILE_REPLACED, type Fix, isReplacing, problem, REPLACES, runSeconds, SIGN_IN_SAVED } from "./model";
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
  /** The Folder row's Reveal. */
  onReveal: () => void;
  /** Opens the settings window at `section`. */
  onOpenSettings?: (section: string) => void;
  /** The engine's `proxy.mode` now; `undefined` until it is read. */
  proxyMode?: Accessor<ProxyMode | undefined> | undefined;
}

export function Overview(props: OverviewProps) {
  const job = () => props.row.job;
  return (
    <div class="detail-sections">
      <PluginPauseAlert
        job={job()}
        isDisabled={props.isDisabled}
        fallback={<ProblemAlert api={props.api} job={job()} sizeBase={props.sizeBase} isDisabled={props.isDisabled} onCommand={props.onCommand} onOpenSettings={props.onOpenSettings} proxyMode={props.proxyMode} />}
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
      <Details row={props.row} queueName={props.queueName} onReveal={props.onReveal} />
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
  proxyMode?: Accessor<ProxyMode | undefined> | undefined;
}

/** Whether the policy sets `proxy.mode`, read for a job that would use a manual proxy with no host or port (P-130); a failed read is taken as no. */
function createProxyModeByPolicy(props: ProblemAlertProps) {
  // A waiting job's failure is its `lastError`, present only while it waits.
  const detail = () => props.job.error?.detail ?? props.job.lastError?.detail;
  const notSet = () => (detail() === "proxy_not_set" ? props.job.id : undefined);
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
  const shown = () => (savedFor() === props.job.id ? SIGN_IN_SAVED : problem(props.job, props.sizeBase, { isProxyModeByPolicy: isProxyModeByPolicy(), isProxyManual: props.proxyMode?.() === "manual" }));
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
            <Prose text={found().text} />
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

