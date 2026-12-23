// Settings → Plugins: **Install from file…** and the installed plugins, each
// with its status and switch (FEATURES §5 "Plugins").

import "./pluginSettings.css";

import { Puzzle } from "lucide-solid";
import { createSignal, For, Match, Show, Switch as Branch } from "solid-js";

import { Button, FieldMessage, InlineAlert, Switch } from "../../components";
import { endSentence, reasonOf } from "../../engine/errors";
import type { Plugins } from "../context";
import type { PluginEntry } from "../contributions";
import { shownText } from "../text";
import { statusRow } from "./rows";

export interface PluginListProps {
  plugins: Plugins;
  choosePackage: () => Promise<string | null>;
  onOpen: (pluginId: string) => void;
  toggle: ReturnType<typeof createToggle>;
}

/** Turns a plugin on or off; a refusal says why in a toast. */
export function createToggle(plugins: Plugins, toast: (message: string) => void) {
  const [pending, setPending] = createSignal<ReadonlySet<string>>(new Set());
  const toggle = async (entry: PluginEntry, isOn: boolean) => {
    setPending((ids) => new Set([...ids, entry.plugin.id]));
    try {
      await (isOn ? plugins.gateway.enable(entry.plugin.id) : plugins.gateway.disable(entry.plugin.id));
    } catch (error: unknown) {
      toast(`Couldn't turn ${isOn ? "on" : "off"} ${entry.plugin.name}: ${endSentence(reasonOf(error))}`);
    } finally {
      setPending((ids) => new Set([...ids].filter((id) => id !== entry.plugin.id)));
    }
  };
  return { isPending: (id: string) => pending().has(id), toggle };
}

function Row(props: { entry: PluginEntry; toggle: ReturnType<typeof createToggle>; onOpen: () => void }) {
  const status = () => statusRow(props.entry.plugin);
  const noteId = () => `plugin-note-${props.entry.plugin.id}`;
  const publisher = () => props.entry.plugin.publisher;
  return (
    <li class="plugin-list-row">
      <Puzzle size={20} stroke-width={1.75} aria-hidden={true} />
      <div class="plugin-list-text">
        <button type="button" class="bw-link-button plugin-list-name" aria-describedby={status().note === undefined ? undefined : noteId()} onClick={() => props.onOpen()}>
          {props.entry.plugin.name}
        </button>
        <span class="plugin-list-meta">
          {shownText(props.entry.plugin.version, "value")}
          <Show when={publisher()}>{(found) => <> · {found().name}<Show when={found().isVerified}> · Verified</Show></>}</Show>
        </span>
        <Show when={status().note}>{(note) => <FieldMessage id={noteId()} severity={note().severity} text={note().text} />}</Show>
      </div>
      <Switch label={`Turn on ${props.entry.plugin.name}`} isOn={status().isOn} disabled={status().isSwitchDisabled || props.toggle.isPending(props.entry.plugin.id)} onChange={(isOn) => void props.toggle.toggle(props.entry, isOn)} />
    </li>
  );
}

function InstallButton(props: { plugins: Plugins; choosePackage: () => Promise<string | null> }) {
  const [isBusy, setBusy] = createSignal(false);
  const [problem, setProblem] = createSignal<string>();
  const install = async () => {
    const path = await props.choosePackage();
    if (path === null) {
      return;
    }
    setBusy(true);
    setProblem(undefined);
    try {
      await props.plugins.gateway.install(path);
    } catch (error: unknown) {
      setProblem(`Couldn't install ${path.split(/[\\/]/).at(-1) ?? path}: ${endSentence(reasonOf(error))}`);
    } finally {
      setBusy(false);
    }
  };
  return (
    <div class="plugin-install">
      <Button isBusy={isBusy()} onClick={() => void install()}>
        Install from file…
      </Button>
      <Show when={problem()}>{(text) => <InlineAlert severity="danger">{text()}</InlineAlert>}</Show>
    </div>
  );
}

export function PluginList(props: PluginListProps) {
  const view = () => props.plugins.view();
  return (
    <Branch>
      <Match when={view().kind === "loading"}>
        <p class="settings-empty" aria-busy={true}>
          Loading plugins…
        </p>
      </Match>
      <Match when={view().kind === "failed" && view()}>{(failed) => <InlineAlert severity="danger">Couldn't read the plugins: {endSentence((failed() as { reason: string }).reason)}</InlineAlert>}</Match>
      <Match when={view().kind === "loaded" && view()}>
        {(loaded) => (
          <>
            <Show when={(loaded() as { canSideload: boolean }).canSideload}>
              <InstallButton plugins={props.plugins} choosePackage={props.choosePackage} />
            </Show>
            <ul class="plugin-list" aria-label="Installed plugins">
              <For each={props.plugins.entries()} fallback={<li class="settings-empty">No plugins installed.</li>}>
                {(entry) => <Row entry={entry} toggle={props.toggle} onOpen={() => props.onOpen(entry.plugin.id)} />}
              </For>
            </ul>
          </>
        )}
      </Match>
    </Branch>
  );
}
