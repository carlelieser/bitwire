// The settings window (FEATURES §5 "Settings"): sections on the left, the
// chosen one, or every match of the search, on the right.

import { createMemo, createSignal, For, Match, onCleanup, Show, Switch } from "solid-js";

import { InlineAlert, ToastHost, toasts } from "../components";
import { failureMessage } from "../engine/failure";
import { EngineApi } from "../engine/rpc.gen";
import { createConnection, type EngineConnection } from "../engine/session";
import type { EngineTransport } from "../engine/transport";
import { PluginsProvider, usePlugins } from "../plugins/context";
import type { PluginGateway } from "../plugins/gateway";
import type { Shell } from "../shell";
import type { ClientSettingsStore } from "./client";
import { createEngineSettings } from "./engine";
import { SectionContent } from "./SectionContent";
import { parseSection, search, type Section, type SectionId, sectionsFor } from "./catalog";
import "./settings.css";

export interface SettingsWindowProps {
  transport: EngineTransport;
  shell: Shell;
  client: ClientSettingsStore;
  /** Plugins the window is given as they are. */
  plugins?: PluginGateway | undefined;
  /** The gateway for the methods `api.hello` listed (A-103); without either, the window shows no plugins. */
  pluginsFor?: ((methods: readonly string[]) => PluginGateway) | undefined;
}

/** The window inside the plugins it shows. */
export function SettingsWindow(props: SettingsWindowProps) {
  const connection = createConnection(props.transport);
  /**
   * The methods the engine listed when last connected, as one key. The window's content is built again
   * when the list changes, as its plugins are: they live in a provider above it, and a list that changes
   * under a connected window means a different engine, whose settings are read afresh.
   */
  const listed = createMemo<string>((previous) => {
    const current = connection.connection();
    return current.kind === "connected" ? current.info.methods.join(",") : previous;
  }, "");
  const gatewayFor = (key: string) => props.plugins ?? (props.pluginsFor?.(key === "" ? [] : key.split(",")));
  return (
    <For each={[listed()]}>
      {(key) => (
        <PluginsProvider gateway={gatewayFor(key)} ports={props.shell}>
          <SettingsContent {...props} connection={connection} />
        </PluginsProvider>
      )}
    </For>
  );
}

function SettingsContent(props: SettingsWindowProps & { connection: EngineConnection }) {
  const connection = props.connection;
  const api = new EngineApi(props.transport);
  const engine = createEngineSettings(api, props.transport, connection.isConnected);
  const dataDir = createMemo<string | undefined>((previous) => {
    const current = connection.connection();
    return current.kind === "connected" ? current.info.dataDir : previous;
  });
  const plugins = usePlugins();
  const sections = createMemo(() => sectionsFor(navigator.platform, plugins?.gateway.isAvailable === true, props.shell.runSetupAgain !== undefined));
  const known = (name: string | null) => sections().find((section) => section.id === parseSection(name))?.id;
  const [query, setQuery] = createSignal("");
  const [chosen, setChosen] = createSignal<SectionId>(known(new URLSearchParams(location.search).get("section")) ?? "general");
  const found = createMemo(() => search(sections(), query()));
  const shown = () => (query().trim() === "" ? found().filter((section) => section.id === chosen()) : found());
  const choose = (id: SectionId) => {
    setQuery("");
    setChosen(id);
  };
  onCleanup(props.shell.onShowSection((name) => choose(known(name) ?? chosen())));
  return (
    <div class="settings-window">
      <ToastHost queue={toasts} />
      <SettingsNav found={found()} query={query()} chosen={chosen()} onQuery={setQuery} onChoose={choose} />
      <main class="settings-content">
        <ConnectionAlert connection={connection} failure={engine.failure()} />
        <For each={shown()} fallback={<p class="settings-empty">No settings for "{query().trim()}"</p>}>
          {(section) => <SectionContent section={section} api={api} engine={engine} client={props.client} shell={props.shell} connection={connection} dataDir={dataDir()} />}
        </For>
      </main>
    </div>
  );
}

function SettingsNav(props: { found: readonly Section[]; query: string; chosen: SectionId; onQuery: (query: string) => void; onChoose: (id: SectionId) => void }) {
  return (
    <nav class="settings-nav" aria-label="Settings sections">
      <input class="bw-input" type="search" placeholder="Search settings" aria-label="Search settings" value={props.query} onInput={(event) => props.onQuery(event.currentTarget.value)} />
      <For each={props.found}>
        {(section) => (
          <button type="button" class="settings-nav-item" aria-current={props.query.trim() === "" && props.chosen === section.id ? "page" : undefined} onClick={() => props.onChoose(section.id)}>
            {section.label}
          </button>
        )}
      </For>
    </nav>
  );
}

function ConnectionAlert(props: { connection: EngineConnection; failure: string | undefined }) {
  const state = () => props.connection.connection();
  const cause = () => {
    const current = state();
    return current.kind === "failed" ? failureMessage(current) : undefined;
  };
  const restart = { label: "Restart engine", onClick: () => props.connection.restart() };
  return (
    <Switch>
      <Match when={state().kind === "stopped" || state().kind === "failed"}>
        <InlineAlert severity="warning" action={restart}>
          Settings are unavailable while the engine is disconnected.
          <Show when={cause()}>{(text) => <p>{text()}</p>}</Show>
        </InlineAlert>
      </Match>
      <Match when={state().kind === "restarting"}>
        <InlineAlert severity="info">Restarting engine…</InlineAlert>
      </Match>
      <Match when={props.failure}>{(text) => <InlineAlert severity="danger">Bitwire couldn't load your settings: {text()}</InlineAlert>}</Match>
    </Switch>
  );
}
