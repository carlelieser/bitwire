// A plugin's page in Settings → Plugins, a drill-in with Back (FEATURES §5
// "Plugins"): its header, the Settings, Permissions, Activity, and About
// tabs, and **Update** and **Uninstall…**.

import { ChevronLeft, Puzzle } from "lucide-solid";
import { createMemo, createSignal, type JSX, Show } from "solid-js";

import { Button, ConfirmDialog, PluginText, Prose, Switch, Tabs } from "../../components";
import { withoutStop } from "../../engine/errors";
import { message, sentence, type Words } from "../../i18n";
import type { Plugins } from "../context";
import type { PluginEntry } from "../contributions";
import { isOpenable } from "../effects";
import { pluginReason } from "../pluginText";
import { AboutTab, ActivityTab, PermissionsTab } from "./InfoTabs";
import type { createToggle } from "./PluginList";
import { PublisherLine, trustOf } from "./PublisherBadge";
import { statusRow } from "./rows";
import type { FolderPicker } from "../../shell";
import { SettingsTab } from "./SettingsTab";
import { UpdateButton } from "./UpdateButton";

type TabId = "settings" | "permissions" | "activity" | "about";

export interface PluginPageProps {
  plugins: Plugins;
  entry: PluginEntry;
  toggle: ReturnType<typeof createToggle>;
  toast: (message: Words) => void;
  chooseFolder?: FolderPicker;
  onBack: () => void;
}

function Header(props: PluginPageProps) {
  const plugin = () => props.entry.plugin;
  const signIn = () => props.entry.description?.signInAction;
  const homepage = () => (plugin().homepage !== undefined && isOpenable(plugin().homepage ?? "") ? plugin().homepage : undefined);
  const status = () => statusRow(plugin());
  return (
    <header class="plugin-page-header">
      <Puzzle size={32} stroke-width={1.5} aria-hidden={true} />
      <div class="plugin-list-text">
        <h2 class="plugin-page-name">
          <PluginText text={plugin().name} />
        </h2>
        <span class="plugin-list-meta">
          {plugin().version}
          {plugin().publisher === undefined ? "" : " · "}
          <PublisherLine publisher={plugin().publisher?.name} trust={trustOf(plugin())} />
        </span>
        <Show when={homepage()}>
          {(url) => (
            <button type="button" class="bw-link-button plugin-homepage" onClick={() => props.plugins.runner.openLink(url(), plugin().name)}>
              {message("plugins-homepage")}
            </button>
          )}
        </Show>
      </div>
      <Show when={signIn()}>
        {(actionId) => <Button onClick={() => void props.plugins.runner.run({ pluginId: plugin().id, pluginName: plugin().name, actionId: actionId(), label: message("plugins-sign-in"), jobIds: [] })}>{message("plugins-sign-in")}</Button>}
      </Show>
      <Show when={props.plugins.gateway.has("toggle")}>
        <Switch label={sentence("plugins-turn-on-label", { plugin: plugin().name })} isOn={status().isOn} disabled={status().isSwitchDisabled || props.toggle.isPending(plugin().id)} onChange={(isOn) => void props.toggle.toggle(props.entry, isOn)} />
      </Show>
    </header>
  );
}

/** **Uninstall…** asks first; "Keep saved credentials" starts off. */
function UninstallButton(props: { plugins: Plugins; entry: PluginEntry; onDone: () => void }) {
  const [isAsking, setAsking] = createSignal(false);
  const uninstall = async (checked: ReadonlySet<string>) => {
    try {
      await props.plugins.gateway.uninstall(props.entry.plugin.id, checked.has("keep"));
      props.onDone();
      return undefined;
    } catch (error: unknown) {
      return sentence("plugins-uninstall-failed", { plugin: props.entry.plugin.name, reason: withoutStop(pluginReason(error)) });
    }
  };
  return (
    <>
      <Button variant="destructive" onClick={() => setAsking(true)}>
        {message("plugins-uninstall-dots")}
      </Button>
      <Show when={isAsking()}>
        <ConfirmDialog
          title={sentence("plugins-uninstall-title", { plugin: props.entry.plugin.name })}
          body={sentence("plugins-uninstall-body", { plugin: props.entry.plugin.name })}
          keep={message("plugins-keep-plugin")}
          confirm={message("plugins-uninstall")}
          checks={[{ id: "keep", label: message("plugins-keep-saved-credentials"), isOn: false }]}
          busy={message("plugins-uninstalling")}
          isHeld={true}
          onClose={() => setAsking(false)}
          onConfirm={uninstall}
        />
      </Show>
    </>
  );
}

/** Which secrets the engine holds; the form starts again when one is saved elsewhere, as by a sign-in. */
function savedSecrets(entry: PluginEntry): string {
  const secrets = (entry.description?.settings ?? []).filter((field) => field.type === "secret" && entry.settings?.[field.id] === true);
  return `#${secrets.map((field) => field.id).join(",")}`;
}

export function PluginPage(props: PluginPageProps) {
  const [chosen, setTab] = createSignal<TabId>("settings");
  const formKey = createMemo(() => props.entry.description !== undefined && savedSecrets(props.entry));
  const settings = (): JSX.Element => (
    <Show when={formKey()} keyed fallback={<p class="settings-empty"><Prose text={sentence(props.entry.problem === undefined ? "plugins-settings-off" : "plugins-form-refused", { plugin: props.entry.plugin.name })} /></p>}>
      {(_key) => <Show when={props.entry.description}>{(description) => <SettingsTab plugins={props.plugins} entry={props.entry} description={description()} onOpenPermissions={() => setTab("permissions")} {...(props.chooseFolder === undefined ? {} : { chooseFolder: props.chooseFolder })} />}</Show>}
    </Show>
  );
  const tabs = createMemo(() => {
    const has = props.plugins.gateway.has.bind(props.plugins.gateway);
    const all: { value: TabId; label: string; isShown: boolean; content: () => JSX.Element }[] = [
      { value: "settings", label: message("plugins-tab-settings"), isShown: has("settingsTab"), content: settings },
      { value: "permissions", label: message("plugins-tab-permissions"), isShown: true, content: () => <PermissionsTab plugins={props.plugins} plugin={props.entry.plugin} toast={props.toast} /> },
      { value: "activity", label: message("plugins-tab-activity"), isShown: has("activity"), content: () => <ActivityTab plugins={props.plugins} plugin={props.entry.plugin} toast={props.toast} /> },
      { value: "about", label: message("plugins-tab-about"), isShown: true, content: () => <AboutTab plugin={props.entry.plugin} /> },
    ];
    return all.filter((each) => each.isShown);
  });
  /** The tab chosen, or the first there is when a part went away under it. */
  const tab = () => (tabs().some((each) => each.value === chosen()) ? chosen() : (tabs()[0]?.value ?? "about"));
  return (
    <div class="plugin-page">
      <button type="button" class="bw-link-button plugin-back" onClick={() => props.onBack()}>
        <ChevronLeft size={16} aria-hidden={true} />
        {message("plugins-back")}
      </button>
      <Header {...props} />
      <Tabs label={sentence("plugins-tabs-label", { plugin: props.entry.plugin.name })} value={tab()} onChange={setTab} tabs={tabs()} />
      <footer class="plugin-page-footer">
        <UpdateButton plugins={props.plugins} entry={props.entry} toast={props.toast} />
        <Show when={props.plugins.gateway.has("uninstall")}>
          <UninstallButton plugins={props.plugins} entry={props.entry} onDone={props.onBack} />
        </Show>
      </footer>
    </div>
  );
}
