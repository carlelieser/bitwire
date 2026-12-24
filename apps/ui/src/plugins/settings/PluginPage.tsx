// A plugin's page in Settings → Plugins, a drill-in with Back (FEATURES §5
// "Plugins"): its header, the Settings, Permissions, Activity, and About
// tabs, and **Update** and **Uninstall…**.

import { ChevronLeft, Puzzle } from "lucide-solid";
import { createMemo, createSignal, type JSX, Show } from "solid-js";

import { Button, ConfirmDialog, Switch, Tabs } from "../../components";
import { endSentence } from "../../engine/errors";
import type { Plugins } from "../context";
import type { PluginEntry } from "../contributions";
import { isOpenable } from "../effects";
import { pluginReason } from "../pluginText";
import { AboutTab, ActivityTab, PermissionsTab } from "./InfoTabs";
import type { createToggle } from "./PluginList";
import { PublisherLine, trustOf } from "./PublisherBadge";
import { statusRow } from "./rows";
import { SettingsTab } from "./SettingsTab";
import { UpdateButton } from "./UpdateButton";

type TabId = "settings" | "permissions" | "activity" | "about";

export interface PluginPageProps {
  plugins: Plugins;
  entry: PluginEntry;
  toggle: ReturnType<typeof createToggle>;
  toast: (message: string) => void;
  chooseFolder?: (current: string) => Promise<string | null>;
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
        <h2 class="plugin-page-name">{plugin().name}</h2>
        <span class="plugin-list-meta">
          {plugin().version}
          {plugin().publisher === undefined ? "" : " · "}
          <PublisherLine publisher={plugin().publisher?.name} trust={trustOf(plugin())} />
        </span>
        <Show when={homepage()}>
          {(url) => (
            <button type="button" class="bw-link-button plugin-homepage" onClick={() => props.plugins.runner.openLink(url(), plugin().name)}>
              Homepage
            </button>
          )}
        </Show>
      </div>
      <Show when={signIn()}>
        {(actionId) => <Button onClick={() => void props.plugins.runner.run({ pluginId: plugin().id, pluginName: plugin().name, actionId: actionId(), label: "Sign in", jobIds: [] })}>Sign in</Button>}
      </Show>
      <Show when={props.plugins.gateway.has("toggle")}>
        <Switch label={`Turn on ${plugin().name}`} isOn={status().isOn} disabled={status().isSwitchDisabled || props.toggle.isPending(plugin().id)} onChange={(isOn) => void props.toggle.toggle(props.entry, isOn)} />
      </Show>
    </header>
  );
}

/** **Uninstall…** asks first; "Keep saved credentials" starts off. */
function UninstallButton(props: { plugins: Plugins; entry: PluginEntry; onDone: () => void }) {
  const [isAsking, setAsking] = createSignal(false);
  const [isBusy, setBusy] = createSignal(false);
  const [problem, setProblem] = createSignal<string>();
  const uninstall = async (checked: ReadonlySet<string>) => {
    setBusy(true);
    setProblem(undefined);
    try {
      await props.plugins.gateway.uninstall(props.entry.plugin.id, checked.has("keep"));
      setAsking(false);
      props.onDone();
    } catch (error: unknown) {
      setProblem(`Couldn't uninstall ${props.entry.plugin.name}: ${endSentence(pluginReason(error))}`);
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      <Button variant="destructive" onClick={() => setAsking(true)}>
        Uninstall…
      </Button>
      <Show when={isAsking()}>
        <ConfirmDialog
          title={`Uninstall ${props.entry.plugin.name}?`}
          body={`${props.entry.plugin.name} and the data it keeps are removed from this device.`}
          keep="Keep plugin"
          confirm="Uninstall"
          checks={[{ id: "keep", label: "Keep saved credentials", isOn: false }]}
          isHeld={true}
          isBusy={isBusy()}
          problem={problem()}
          onClose={() => setAsking(false)}
          onConfirm={(checked) => void uninstall(checked)}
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
    <Show when={formKey()} keyed fallback={<p class="settings-empty">{props.entry.problem === undefined ? `Turn on ${props.entry.plugin.name} to change its settings.` : `${props.entry.plugin.name} sent settings Bitwire can't show.`}</p>}>
      {(_key) => <Show when={props.entry.description}>{(description) => <SettingsTab plugins={props.plugins} entry={props.entry} description={description()} onOpenPermissions={() => setTab("permissions")} {...(props.chooseFolder === undefined ? {} : { chooseFolder: props.chooseFolder })} />}</Show>}
    </Show>
  );
  const tabs = createMemo(() => {
    const has = props.plugins.gateway.has.bind(props.plugins.gateway);
    const all: { value: TabId; label: string; isShown: boolean; content: () => JSX.Element }[] = [
      { value: "settings", label: "Settings", isShown: has("settingsTab"), content: settings },
      { value: "permissions", label: "Permissions", isShown: true, content: () => <PermissionsTab plugins={props.plugins} plugin={props.entry.plugin} toast={props.toast} /> },
      { value: "activity", label: "Activity", isShown: has("activity"), content: () => <ActivityTab plugins={props.plugins} plugin={props.entry.plugin} toast={props.toast} /> },
      { value: "about", label: "About", isShown: true, content: () => <AboutTab plugin={props.entry.plugin} /> },
    ];
    return all.filter((each) => each.isShown);
  });
  /** The tab chosen, or the first there is when a part went away under it. */
  const tab = () => (tabs().some((each) => each.value === chosen()) ? chosen() : (tabs()[0]?.value ?? "about"));
  return (
    <div class="plugin-page">
      <button type="button" class="bw-link-button plugin-back" onClick={() => props.onBack()}>
        <ChevronLeft size={16} aria-hidden={true} />
        Back
      </button>
      <Header {...props} />
      <Tabs label={`${props.entry.plugin.name} tabs`} value={tab()} onChange={setTab} tabs={tabs()} />
      <footer class="plugin-page-footer">
        <UpdateButton plugins={props.plugins} entry={props.entry} toast={props.toast} />
        <Show when={props.plugins.gateway.has("uninstall")}>
          <UninstallButton plugins={props.plugins} entry={props.entry} onDone={props.onBack} />
        </Show>
      </footer>
    </div>
  );
}
