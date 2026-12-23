// A plugin's page in Settings → Plugins, a drill-in with Back (FEATURES §5
// "Plugins"): its header, the Settings, Permissions, Activity, and About
// tabs, and **Update** and **Uninstall…**.

import { ChevronLeft, Puzzle } from "lucide-solid";
import { createMemo, createSignal, type JSX, Show } from "solid-js";

import { Button, ConfirmDialog, Sheet, Switch, Tabs } from "../../components";
import { endSentence, reasonOf } from "../../engine/errors";
import type { Plugins } from "../context";
import type { PluginEntry } from "../contributions";
import { isOpenable } from "../effects";
import { pluginReason } from "../pluginText";
import type { CapabilityView, PluginView } from "../wire";
import { AboutTab, ActivityTab, PermissionsTab } from "./InfoTabs";
import type { createToggle } from "./PluginList";
import { PublisherLine } from "./PublisherBadge";
import { statusRow } from "./rows";
import { CapabilityList, HighRiskConsent, isConsented } from "./CapabilityReview";
import { SettingsTab } from "./SettingsTab";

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
          <PublisherLine plugin={plugin()} />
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
      <Switch label={`Turn on ${plugin().name}`} isOn={status().isOn} disabled={status().isSwitchDisabled || props.toggle.isPending(plugin().id)} onChange={(isOn) => void props.toggle.toggle(props.entry, isOn)} />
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
      setProblem(`Couldn't uninstall ${props.entry.plugin.name}: ${endSentence(reasonOf(error))}`);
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
          keep="Cancel"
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

/** An update that asks for new capabilities shows only those, and installs on **Approve and update** (FEATURES §5 "Install review"). */
function UpdateApproval(props: { plugin: PluginView; version: string; capabilities: readonly CapabilityView[]; onApprove: () => void; onKeep: () => void }) {
  const [isUnderstood, setUnderstood] = createSignal(false);
  const footer = (
    <>
      <Button onClick={() => props.onKeep()}>Keep current version</Button>
      <Button variant="primary" disabled={!isConsented(props.capabilities, isUnderstood())} onClick={() => props.onApprove()}>
        Approve and update
      </Button>
    </>
  );
  return (
    <Sheet title={`Update ${props.plugin.name} to ${props.version}?`} fromPlugin={props.plugin.name} isOpen={true} width={520} onClose={() => props.onKeep()} footer={footer}>
      <div class="plugin-sheet-body">
        <p class="plugin-message">{`${props.plugin.name} ${props.version} asks for new permissions. Until you approve them, ${props.plugin.name} ${props.plugin.version} keeps running.`}</p>
        <CapabilityList label="New permissions" capabilities={props.capabilities} />
        <HighRiskConsent pluginName={props.plugin.name} capabilities={props.capabilities} isUnderstood={isUnderstood()} onChange={setUnderstood} />
      </div>
    </Sheet>
  );
}

function UpdateButton(props: { plugins: Plugins; entry: PluginEntry; toast: (message: string) => void }) {
  const [isBusy, setBusy] = createSignal(false);
  const [isAsking, setAsking] = createSignal(false);
  const update = () => {
    setAsking(false);
    setBusy(true);
    props.plugins.gateway
      .update(props.entry.plugin.id)
      .catch((error: unknown) => props.toast(`Couldn't update ${props.entry.plugin.name}: ${endSentence(pluginReason(error))}`))
      .finally(() => setBusy(false));
  };
  return (
    <Show when={props.entry.plugin.update}>
      {(offered) => (
        <>
          <Button isBusy={isBusy()} onClick={() => (offered().addsCapabilities ? setAsking(true) : update())}>
            {offered().addsCapabilities ? `Update to ${offered().version}…` : `Update to ${offered().version}`}
          </Button>
          <Show when={isAsking()}>
            <UpdateApproval plugin={props.entry.plugin} version={offered().version} capabilities={offered().newCapabilities ?? []} onApprove={update} onKeep={() => setAsking(false)} />
          </Show>
        </>
      )}
    </Show>
  );
}

/** Which secrets the engine holds; the form starts again when one is saved elsewhere, as by a sign-in. */
function savedSecrets(entry: PluginEntry): string {
  const secrets = (entry.description?.settings ?? []).filter((field) => field.type === "secret" && entry.settings?.[field.id] === true);
  return `#${secrets.map((field) => field.id).join(",")}`;
}

export function PluginPage(props: PluginPageProps) {
  const [tab, setTab] = createSignal<TabId>("settings");
  const formKey = createMemo(() => props.entry.description !== undefined && savedSecrets(props.entry));
  const settings = (): JSX.Element => (
    <Show when={formKey()} keyed fallback={<p class="settings-empty">{props.entry.problem === undefined ? `Turn on ${props.entry.plugin.name} to change its settings.` : `${props.entry.plugin.name} sent settings Bitwire can't show.`}</p>}>
      {(_key) => <Show when={props.entry.description}>{(description) => <SettingsTab plugins={props.plugins} entry={props.entry} description={description()} onOpenPermissions={() => setTab("permissions")} {...(props.chooseFolder === undefined ? {} : { chooseFolder: props.chooseFolder })} />}</Show>}
    </Show>
  );
  return (
    <div class="plugin-page">
      <button type="button" class="bw-link-button plugin-back" onClick={() => props.onBack()}>
        <ChevronLeft size={16} aria-hidden={true} />
        Back
      </button>
      <Header {...props} />
      <Tabs
        label={`${props.entry.plugin.name} tabs`}
        value={tab()}
        onChange={setTab}
        tabs={[
          { value: "settings", label: "Settings", content: settings },
          { value: "permissions", label: "Permissions", content: () => <PermissionsTab plugins={props.plugins} plugin={props.entry.plugin} toast={props.toast} /> },
          { value: "activity", label: "Activity", content: () => <ActivityTab plugins={props.plugins} plugin={props.entry.plugin} toast={props.toast} /> },
          { value: "about", label: "About", content: () => <AboutTab plugin={props.entry.plugin} /> },
        ]}
      />
      <footer class="plugin-page-footer">
        <UpdateButton plugins={props.plugins} entry={props.entry} toast={props.toast} />
        <UninstallButton plugins={props.plugins} entry={props.entry} onDone={props.onBack} />
      </footer>
    </div>
  );
}
