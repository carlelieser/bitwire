import { createMemo, createSignal, For, Match, onCleanup, Show, Switch } from "solid-js";

import { InlineAlert, ToastHost, toasts } from "../components";
import { message } from "../i18n";
import { failureMessage } from "../engine/failure";
import { EngineApi } from "../engine/rpc.gen";
import { createConnection, type EngineConnection } from "../engine/session";
import type { EngineTransport } from "../engine/transport";
import { usePlugins } from "../plugins/context";
import { createListedMethods, EnginePlugins, type PluginsFor } from "../plugins/EnginePlugins";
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
  plugins?: PluginGateway | undefined;
  /** The gateway for the methods `api.hello` listed; without either, the window shows no plugins. */
  pluginsFor?: PluginsFor | undefined;
}

export function SettingsWindow(props: SettingsWindowProps) {
  const connection = createConnection(props.transport);
  return (
    <EnginePlugins listed={createListedMethods(connection.connection)} plugins={props.plugins} pluginsFor={props.pluginsFor} ports={props.shell} generation={connection.generation}>
      <SettingsContent {...props} connection={connection} />
    </EnginePlugins>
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
        <For each={shown()} fallback={<p class="settings-empty">{message("settings-no-settings-for", { query: query().trim() })}</p>}>
          {(section) => <SectionContent section={section} api={api} engine={engine} client={props.client} shell={props.shell} connection={connection} dataDir={dataDir()} />}
        </For>
      </main>
    </div>
  );
}

function SettingsNav(props: { found: readonly Section[]; query: string; chosen: SectionId; onQuery: (query: string) => void; onChoose: (id: SectionId) => void }) {
  return (
    <nav class="settings-nav" aria-label={message("settings-sections-label")}>
      <input class="bw-input" type="search" placeholder={message("settings-search-placeholder")} aria-label={message("settings-search-label")} value={props.query} onInput={(event) => props.onQuery(event.currentTarget.value)} />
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
  const restart = { label: message("settings-restart-engine"), onClick: () => props.connection.restart() };
  return (
    <Switch>
      <Match when={state().kind === "stopped" || state().kind === "failed"}>
        <InlineAlert severity="warning" action={restart}>
          {message("settings-unavailable-disconnected")}
          <Show when={cause()}>{(text) => <p>{text()}</p>}</Show>
        </InlineAlert>
      </Match>
      <Match when={state().kind === "restarting"}>
        <InlineAlert severity="info">{message("settings-restarting-engine")}</InlineAlert>
      </Match>
      <Match when={props.failure}>{(text) => <InlineAlert severity="danger">{message("settings-load-failed", { reason: text() })}</InlineAlert>}</Match>
    </Switch>
  );
}
