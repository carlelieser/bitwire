import { createEffect, createSignal, onCleanup, Show } from "solid-js";

import { reasonOf, refusalOf } from "../engine/errors";
import { message, type Words } from "../i18n";
import { Button, ConfirmDialog } from "../components";
import type { EngineConnection } from "../engine/session";
import type { Shell } from "../shell";
import { clearCompleted, countCompleted, downloads, resetAll, revealDataFolder, runSetupAgain } from "./actions";
import type { SectionsProps } from "./SectionContent";
import { Row } from "./Row";

export function RestartEngine(props: { connection: EngineConnection; label: string }) {
  const isRestarting = () => props.connection.connection().kind === "restarting";
  return (
    <Row label={props.label} messageId="restart-message">
      <Button disabled={isRestarting()} onClick={props.connection.restart}>
        {isRestarting() ? message("settings-restarting") : message("settings-restart-engine")}
      </Button>
    </Row>
  );
}

function createResult() {
  const [problem, setProblem] = createSignal<string>();
  const [note, setNote] = createSignal<string>();
  const run = async (action: () => Promise<string | undefined>) => {
    setProblem(undefined);
    setNote(undefined);
    try {
      setNote(await action());
    } catch (error) {
      setProblem(reasonOf(error));
    }
  };
  return { problem, note, run };
}

export function ClearCompleted(props: SectionsProps & { label: string }) {
  const result = createResult();
  const [count, setCount] = createSignal(0);
  const ask = () =>
    result.run(async () => {
      setCount(await countCompleted(props.api));
      return count() === 0 ? message("settings-no-completed") : undefined;
    });
  /** The refusal, or `undefined` when the engine took them off the list; the question shows it. */
  const clear = async () => {
    try {
      await clearCompleted(props.api);
      return undefined;
    } catch (error) {
      return refusalOf(error, reasonOf(error));
    }
  };
  return (
    <Row label={props.label} messageId="clear-message" problem={result.problem()} note={result.note()}>
      <Button disabled={!props.connection.isConnected()} onClick={() => void ask()}>
        {message("settings-clear-completed")}
      </Button>
      <Show when={count() > 0}>
        <ConfirmDialog
          title={message("settings-clear-completed-title", { downloads: downloads(count(), "completed ") })}
          body={message("settings-clear-body")}
          keep={message("settings-keep")}
          confirm={message("settings-clear-confirm")}
          busy={message("settings-clearing")}
          isHeld={true}
          onClose={() => setCount(0)}
          onConfirm={clear}
        />
      </Show>
    </Row>
  );
}

export function DataFolder(props: { shell: Shell; dataDir: string | undefined; label: string }) {
  const [problem, setProblem] = createSignal<string>();
  return (
    <Row label={props.label} messageId="data-folder-message" problem={problem()}>
      <div class="setting-folder">
        <span class="setting-path">{props.dataDir ?? "—"}</span>
        <Button onClick={() => void revealDataFolder(props.shell).then(setProblem)}>{message("settings-reveal")}</Button>
      </div>
    </Row>
  );
}

/** While Start failed shows, the flow cannot open, so the button says to restart the engine first. */
export function RunSetup(props: { shell: Shell; connection: EngineConnection; label: string }) {
  const [problem, setProblem] = createSignal<Words>();
  const [isRefused, setIsRefused] = createSignal(false);
  onCleanup(props.shell.onSetupRefused?.(() => setIsRefused(true)) ?? (() => undefined));
  // The main window refused it at Start failed, which ends for every window when the engine returns (#433).
  createEffect(() => props.connection.isConnected() && setIsRefused(false));
  const isFailed = () => props.connection.connection().kind === "failed";
  const isWaiting = () => isFailed() || isRefused();
  const ask = () => (setIsRefused(false), void runSetupAgain(props.shell).then(setProblem));
  return (
    <Row label={props.label} messageId="run-setup-message" problem={isWaiting() ? undefined : problem()} note={isWaiting() ? message("settings-run-setup-restart-first") : undefined}>
      <Button disabled={isFailed()} onClick={ask}>
        {props.label}
      </Button>
    </Row>
  );
}

export function ExportDiagnostics(props: { api: import("../engine/rpc.gen").EngineApi; shell: Shell; label: string }) {
  const [problem, setProblem] = createSignal<string>();
  const [note, setNote] = createSignal<string>();
  const exportDiagnostics = async () => {
    setProblem(undefined);
    setNote(undefined);
    try {
      const diagnostics = await props.api.engineDiagnostics();
      await props.shell.saveDiagnostics(JSON.stringify(diagnostics));
      setNote(message("settings-diagnostics-saved"));
    } catch (error) {
      setProblem(reasonOf(error));
    }
  };
  return (
    <Row label={props.label} messageId="export-diagnostics-message" problem={problem()} note={note()}>
      <Button onClick={() => void exportDiagnostics()}>{props.label}</Button>
    </Row>
  );
}

export function ResetAll(props: SectionsProps & { label: string }) {
  const [isAsking, setAsking] = createSignal(false);
  return (
    <Row label={props.label} messageId="reset-message" isAction>
      <Button disabled={!props.engine.isReady()} onClick={() => setAsking(true)}>
        {message("settings-reset-all")}
      </Button>
      <Show when={isAsking()}>
        <ConfirmDialog
          title={message("settings-reset-title")}
          body={message("settings-reset-body")}
          keep={message("settings-keep")}
          confirm={message("settings-reset-confirm")}
          busy={message("settings-resetting")}
          isHeld={true}
          onClose={() => setAsking(false)}
          onConfirm={() => resetAll(props)}
        />
      </Show>
    </Row>
  );
}

