// The content of each settings section (FEATURES §5 "Settings").

import { createResource, createSignal, type JSX, Match, Show, Switch } from "solid-js";

import { reasonOf } from "../engine/errors";
import { Button, ConfirmDialog, InlineAlert, SegmentedControl, Switch as Toggle } from "../components";
import type { EngineApi } from "../engine/rpc.gen";
import type { EngineConnection } from "../engine/session";
import type { Shell } from "../shell";
import { canRestore, clearCompleted, countCompleted, downloads, resetAll, restore, revealDataFolder, type Stores } from "./actions";
import type { ClientSettingsStore } from "./client";
import { DurationSetting } from "./DurationSetting";
import { ChoiceSetting, FolderSetting, NumberSetting, SwitchSetting as EngineSwitch } from "./EngineFields";
import { InsecureHostsSetting } from "./InsecureHosts";
import { createLeftOver, leftOverText } from "./leftOver";
import { Row } from "./Row";
import { CHANNELS, CheckNow } from "./UpdateFields";
import type { Section } from "./catalog";
import { PREALLOCATE, REMOTE_CHANGE, segmentSizes } from "./values";

export interface SectionsProps extends Stores {
  api: EngineApi;
  shell: Shell;
  connection: EngineConnection;
  dataDir: string | undefined;
}

const THEME_OPTIONS = [
  { value: "system", label: "System" },
  { value: "light", label: "Light" },
  { value: "dark", label: "Dark" },
] as const;

const DENSITY_OPTIONS = [
  { value: "comfortable", label: "Comfortable" },
  { value: "compact", label: "Compact" },
] as const;

/** A section with the settings `section` lists, which a search may have narrowed. */
export function SectionContent(props: SectionsProps & { section: Section }) {
  const row = (id: string, content: (label: string) => JSX.Element) => <Show when={props.section.settings[id]}>{(label) => content(label())}</Show>;
  return (
    <section class="settings-section" aria-labelledby={`section-${props.section.id}`}>
      <h1 id={`section-${props.section.id}`} class="title">
        {props.section.label}
      </h1>
      <Switch>
        <Match when={props.section.id === "general"}>
          <TrayNotice shell={props.shell} />
          <LeftOverNotice shell={props.shell} />
          {row("folder", (label) => <FolderSetting engine={props.engine} label={label} chooseFolder={props.shell.chooseFolder} />)}
          {row("skipAddDialog", (label) => <SwitchSetting client={props.client} label={label} setting="skipAddDialog" />)}
          {row("updateCheck", (label) => <EngineSwitch engine={props.engine} setting="update.check" label={label} />)}
          {row("updateChannel", (label) => <ChoiceSetting engine={props.engine} setting="update.channel" label={label} options={() => CHANNELS} />)}
          {row("updateNow", (label) => <CheckNow shell={props.shell} engine={props.engine} label={label} />)}
          {row("showSpeed", (label) => <SwitchSetting client={props.client} label={label} setting="showSpeed" />)}
          {row("alwaysInDock", (label) => <SwitchSetting client={props.client} label={label} setting="alwaysInDock" />)}
        </Match>
        <Match when={props.section.id === "appearance"}>
          {row("theme", (label) => <AppearanceChoice {...props} label={label} setting="theme" />)}
          {row("density", (label) => <AppearanceChoice {...props} label={label} setting="density" />)}
        </Match>
        <Match when={props.section.id === "downloads"}>
          {row("publishedChecksums", (label) => <EngineSwitch engine={props.engine} setting="checksum.sidecar_discovery" label={label} />)}
          {row("clear", (label) => <ClearCompleted {...props} label={label} />)}
        </Match>
        <Match when={props.section.id === "connections"}>
          {row("perJob", (label) => <NumberSetting engine={props.engine} setting="connections.per_job" label={label} min={1} max={32} />)}
          {row("perHost", (label) => <NumberSetting engine={props.engine} setting="connections.per_host" label={label} min={1} max={64} />)}
          {row("total", (label) => <NumberSetting engine={props.engine} setting="connections.global" label={label} min={1} max={256} />)}
          {row("minSegment", (label) => <ChoiceSetting engine={props.engine} setting="connections.min_segment" label={label} options={segmentSizes} />)}
          {row("readTimeout", (label) => <DurationSetting engine={props.engine} setting="connections.read_timeout" label={label} />)}
          {row("stallAfter", (label) => <DurationSetting engine={props.engine} setting="connections.stall_after" label={label} />)}
          {row("maxAttempts", (label) => <NumberSetting engine={props.engine} setting="retry.max_attempts" label={label} min={0} max={50} />)}
          {row("maxAfter", (label) => <DurationSetting engine={props.engine} setting="retry.max_after" label={label} />)}
        </Match>
        <Match when={props.section.id === "advanced"}>
          {row("preallocate", (label) => <ChoiceSetting engine={props.engine} setting="storage.preallocate" label={label} options={() => PREALLOCATE} />)}
          {row("onRemoteChange", (label) => <ChoiceSetting engine={props.engine} setting="resume.on_remote_change" label={label} options={() => REMOTE_CHANGE} />)}
          {row("insecureHosts", (label) => <InsecureHostsSetting engine={props.engine} label={label} />)}
          {row("restart", (label) => <RestartEngine connection={props.connection} label={label} />)}
          {row("dataFolder", (label) => <DataFolder shell={props.shell} dataDir={props.dataDir} label={label} />)}
          {row("resetAll", (label) => <ResetAll {...props} label={label} />)}
        </Match>
      </Switch>
      <Show when={canRestore(props.section.id)}>
        <RestoreDefaults {...props} />
      </Show>
    </section>
  );
}

function AppearanceChoice(props: SectionsProps & { label: string; setting: "theme" | "density" }) {
  return (
    <Row label={props.label} messageId={`${props.setting}-message`}>
      <Show
        when={props.setting === "theme"}
        fallback={<SegmentedControl label={props.label} value={props.client.settings().density} options={DENSITY_OPTIONS} onChange={(density) => props.client.patch({ density })} />}
      >
        <SegmentedControl label={props.label} value={props.client.settings().theme} options={THEME_OPTIONS} onChange={(theme) => props.client.patch({ theme })} />
      </Show>
    </Row>
  );
}

function SwitchSetting(props: { client: ClientSettingsStore; label: string; setting: "showSpeed" | "alwaysInDock" | "skipAddDialog" }) {
  return (
    <Row label={props.label} messageId={`${props.setting}-message`}>
      <Toggle label={props.label} isOn={props.client.settings()[props.setting]} onChange={(isOn) => props.client.patch({ [props.setting]: isOn })} />
    </Row>
  );
}

/** A `config.toml` in the data folder, which the engine no longer reads. */
function LeftOverNotice(props: { shell: Shell }) {
  const left = createLeftOver(props.shell, localStorage);
  return (
    <Show when={left.notice()}>
      {(leftOver) => (
        <InlineAlert severity="info" action={{ label: "Dismiss", onClick: left.dismiss }}>
          {leftOverText(leftOver())}
        </InlineAlert>
      )}
    </Show>
  );
}

/** Some Linux desktops have no place for the tray icon. */
function TrayNotice(props: { shell: Shell }) {
  const [hasTray] = createResource(() => props.shell.hasTray());
  return (
    <Show when={hasTray() === false}>
      <InlineAlert severity="info">Your desktop doesn't show tray icons. Closing the window minimizes Bitwire.</InlineAlert>
    </Show>
  );
}

function RestartEngine(props: { connection: EngineConnection; label: string }) {
  const isRestarting = () => props.connection.connection().kind === "restarting";
  return (
    <Row label={props.label} messageId="restart-message">
      <Button disabled={isRestarting()} onClick={props.connection.restart}>
        {isRestarting() ? "Restarting…" : "Restart engine"}
      </Button>
    </Row>
  );
}

/** What an action said, under its button. */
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

function ClearCompleted(props: SectionsProps & { label: string }) {
  const result = createResult();
  const [count, setCount] = createSignal(0);
  const ask = () =>
    result.run(async () => {
      setCount(await countCompleted(props.api));
      return count() === 0 ? "There are no completed downloads." : undefined;
    });
  const clear = () =>
    result.run(async () => {
      await clearCompleted(props.api);
      return undefined;
    });
  return (
    <Row label={props.label} messageId="clear-message" problem={result.problem()} note={result.note()}>
      <Button disabled={!props.connection.isConnected()} onClick={() => void ask()}>
        Clear completed
      </Button>
      <Show when={count() > 0}>
        <ConfirmDialog
          title={`Clear ${downloads(count(), "completed ")}?`}
          body="The files stay on disk."
          keep="Keep"
          confirm="Clear"
          onClose={() => setCount(0)}
          onConfirm={() => void clear()}
        />
      </Show>
    </Row>
  );
}

function DataFolder(props: { shell: Shell; dataDir: string | undefined; label: string }) {
  const [problem, setProblem] = createSignal<string>();
  return (
    <Row label={props.label} messageId="data-folder-message" problem={problem()}>
      <div class="setting-folder">
        <span class="setting-path">{props.dataDir ?? "—"}</span>
        <Button onClick={() => void revealDataFolder(props.shell).then(setProblem)}>Reveal</Button>
      </div>
    </Row>
  );
}

function ResetAll(props: SectionsProps & { label: string }) {
  const [isAsking, setAsking] = createSignal(false);
  const [problem, setProblem] = createSignal<string>();
  return (
    <Row label={props.label} messageId="reset-message" problem={problem()}>
      <Button disabled={!props.engine.isReady()} onClick={() => setAsking(true)}>
        Reset all settings
      </Button>
      <Show when={isAsking()}>
        <ConfirmDialog
          title="Reset all settings?"
          body="Queues, categories, and downloads are not affected."
          keep="Keep"
          confirm="Reset"
          onClose={() => setAsking(false)}
          onConfirm={() => void resetAll(props).then(setProblem)}
        />
      </Show>
    </Row>
  );
}

function RestoreDefaults(props: SectionsProps & { section: Section }) {
  const [isAsking, setAsking] = createSignal(false);
  const [problem, setProblem] = createSignal<string>();
  const isEnabled = () => props.section.id === "appearance" || props.engine.isReady();
  return (
    <div class="settings-restore">
      <Button disabled={!isEnabled()} onClick={() => setAsking(true)}>
        Restore defaults
      </Button>
      <Show when={problem()}>{(text) => <p role="alert">{text()}</p>}</Show>
      <Show when={isAsking()}>
        <ConfirmDialog
          title={`Restore defaults for ${props.section.label}?`}
          body="Your changes in this section will be lost."
          keep="Keep"
          confirm="Restore"
          onClose={() => setAsking(false)}
          onConfirm={() => void restore(props, props.section.id).then(setProblem)}
        />
      </Show>
    </div>
  );
}
