import { type JSX, Match, Show, Switch } from "solid-js";

import { message } from "../i18n";
import type { EngineApi } from "../engine/rpc.gen";
import { BROWSER_SCHEDULER, type Scheduler } from "../engine/scheduler";
import type { EngineConnection } from "../engine/session";
import type { Shell } from "../shell";
import { canRestore, type Stores } from "./actions";
import { ClearCompleted, DataFolder, ExportDiagnostics, ResetAll, RestartEngine, RunSetup } from "./ActionFields";
import { AppearanceChoice, SwitchSetting } from "./ClientFields";
import { ClipboardSetting } from "./ClipboardFields";
import { ConflictSetting } from "./ConflictSetting";
import { NotificationSwitch, PermissionNotice, SystemSettingsLink } from "./NotificationFields";
import { DurationSetting } from "./DurationSetting";
import { ChoiceSetting, EngineSwitchSetting, FolderSetting, NumberSetting } from "./EngineFields";
import { HistorySetting } from "./HistorySetting";
import { InsecureHostsSetting } from "./InsecureHosts";
import { DownloadLimitSetting, PresetsSetting } from "./LimitFields";
import { ConfigNotPrivateNotice, LeftOverNotice, StartWarnings, TrayNotice } from "./Notices";
import { ProxyRows } from "./proxy/ProxyRows";
import { RestoreDefaults } from "./RestoreDefaults";
import { CategoriesRows } from "./categories/CategoriesSection";
import { PluginsSection } from "../plugins/settings/PluginsSection";
import { CHANNELS, CheckNow } from "./UpdateFields";
import type { Section } from "./catalog";
import { idleExits, preallocateChoices, remoteChangeChoices, segmentSizes } from "./values";

export interface SectionsProps extends Stores {
  api: EngineApi;
  shell: Shell;
  connection: EngineConnection;
  dataDir: string | undefined;
  /** Delayed work in a section; the browser's timers unless a test gives its own. */
  scheduler?: Scheduler;
}

export function SectionContent(props: SectionsProps & { section: Section }) {
  const row = (id: string, content: (label: string) => JSX.Element) => <Show when={props.section.settings[id]}>{(label) => content(label())}</Show>;
  return (
    <section class="settings-section" aria-labelledby={`section-${props.section.id}`}>
      <h1 id={`section-${props.section.id}`} class="title">
        {props.section.label}
      </h1>
      <StartWarnings engine={props.engine} section={props.section.id} />
      <Switch>
        <Match when={props.section.id === "general"}>
          <ConfigNotPrivateNotice engine={props.engine} />
          <TrayNotice shell={props.shell} />
          <LeftOverNotice shell={props.shell} />
          {row("folder", (label) => <FolderSetting engine={props.engine} label={label} chooseFolder={props.shell.chooseFolder} />)}
          {row("sortByCategory", (label) => <EngineSwitchSetting engine={props.engine} setting="storage.sort_by_category" label={label} />)}
          {row("skipAddDialog", (label) => <SwitchSetting client={props.client} label={label} setting="skipAddDialog" />)}
          {row("clipboard", (label) => <ClipboardSetting engine={props.engine} shell={props.shell} label={label} />)}
          {row("updateCheck", (label) => <EngineSwitchSetting engine={props.engine} setting="update.check" label={label} />)}
          {row("updateChannel", (label) => <ChoiceSetting engine={props.engine} setting="update.channel" label={label} options={() => CHANNELS} />)}
          {row("updateNow", (label) => <CheckNow shell={props.shell} engine={props.engine} label={label} />)}
          {row("showSpeed", (label) => <SwitchSetting client={props.client} label={label} setting="showSpeed" />)}
          {row("alwaysInDock", (label) => <SwitchSetting client={props.client} label={label} setting="alwaysInDock" />)}
          {row("runSetup", (label) => <RunSetup shell={props.shell} connection={props.connection} label={label} />)}
        </Match>
        <Match when={props.section.id === "appearance"}>
          {row("theme", (label) => <AppearanceChoice {...props} label={label} setting="theme" />)}
          {row("density", (label) => <AppearanceChoice {...props} label={label} setting="density" />)}
        </Match>
        <Match when={props.section.id === "notifications"}>
          <PermissionNotice shell={props.shell} />
          {row("finished", (label) => <NotificationSwitch client={props.client} label={label} setting="notifyFinished" />)}
          {row("failed", (label) => <NotificationSwitch client={props.client} label={label} setting="notifyFailed" />)}
          {row("added", (label) => <NotificationSwitch client={props.client} label={label} setting="notifyAdded" />)}
          {row("clipboard", (label) => <NotificationSwitch client={props.client} label={label} setting="notifyClipboard" />)}
          {row("system", (label) => <SystemSettingsLink shell={props.shell} label={label} />)}
        </Match>
        <Match when={props.section.id === "downloads"}>
          {row("conflict", (label) => <ConflictSetting engine={props.engine} label={label} scheduler={props.scheduler ?? BROWSER_SCHEDULER} />)}
          {row("publishedChecksums", (label) => <EngineSwitchSetting engine={props.engine} setting="checksum.sidecar_discovery" label={label} />)}
          {row("history", (label) => <HistorySetting engine={props.engine} api={props.api} label={label} scheduler={props.scheduler ?? BROWSER_SCHEDULER} />)}
          {row("clear", (label) => <ClearCompleted {...props} label={label} />)}
        </Match>
        <Match when={props.section.id === "categories"}>
          <CategoriesRows engine={props.engine} api={props.api} section={props.section} chooseFolder={props.shell.chooseFolder} />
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
        <Match when={props.section.id === "limits"}>
          {row("download", (label) => <DownloadLimitSetting engine={props.engine} label={label} />)}
          {row("presets", (label) => <PresetsSetting engine={props.engine} label={label} />)}
        </Match>
        <Match when={props.section.id === "proxies"}>
          <ProxyRows engine={props.engine} section={props.section} />
        </Match>
        <Match when={props.section.id === "plugins"}>
          <PluginsSection choosePackage={props.shell.choosePluginPackage} chooseFolder={props.shell.chooseFolder} />
        </Match>
        <Match when={props.section.id === "advanced"}>
          {row("preallocate", (label) => <ChoiceSetting engine={props.engine} setting="storage.preallocate" label={label} options={() => preallocateChoices()} />)}
          {row("onRemoteChange", (label) => <ChoiceSetting engine={props.engine} setting="resume.on_remote_change" label={label} options={() => remoteChangeChoices()} />)}
          {row("insecureHosts", (label) => <InsecureHostsSetting engine={props.engine} label={label} />)}
          {row("idleExit", (label) => <ChoiceSetting engine={props.engine} setting="engine.idle_exit" label={label} options={idleExits} />)}
          {row("restart", (label) => <RestartEngine connection={props.connection} label={label} />)}
          {row("dataFolder", (label) => <DataFolder shell={props.shell} dataDir={props.dataDir} label={label} />)}
          {row("resetAll", (label) => <ResetAll {...props} label={label} />)}
          {row("diagnostics", (label) => <ExportDiagnostics api={props.api} shell={props.shell} label={label} />)}
          {row("experimental", (label) => (
            <>
              <EngineSwitchSetting engine={props.engine} setting="experimental.torrent_dht" label={label} />
              <p class="settings-empty">{message("settings-export-diagnostics-note")}</p>
            </>
          ))}
        </Match>
      </Switch>
      <Show when={canRestore(props.section.id)}>
        <RestoreDefaults {...props} />
      </Show>
    </section>
  );
}

