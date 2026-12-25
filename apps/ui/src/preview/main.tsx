// Entry of the browser preview: the real windows over a fake engine and a
// fake shell. Nothing here is part of the production build (`index.html`
// never reaches it).

import "../styles";

import { render } from "solid-js/web";

import { AddWindow } from "../add/AddWindow";
import { App } from "../App";
import { startLocale } from "../i18n";
import { LimitWindow } from "../limits/LimitWindow";
import { engineGateway } from "../plugins/engineGateway";
import { SettingsWindow } from "../settings/SettingsWindow";
import { createClientSettingsFor } from "../settings/apply";
import { FakeEngine } from "./engine";
import { FakePlugins } from "./fakePlugins";
import { measureScroll as measureViewport, type FrameReport, type ScrollRun } from "./frames";
import { Launcher } from "./Launcher";
import { NEARLY_TOO_LONG } from "./longPathJobs";
import { parseQuery, type PreviewWindow, previewHref, seedStorage } from "./query";
import { SCENARIOS } from "./scenario";
import { createFakeShell, type ShellCalls } from "./shell";
import { FakeTransport } from "./transport";

const root = document.getElementById("root");
if (root === null) {
  throw new Error("preview.html has no #root element");
}
const query = parseQuery(location.search);
seedStorage(localStorage, query);
startLocale({ locale: query.locale }, document.documentElement);
document.documentElement.dataset["bitwirePreview"] = query.scenario;
document.title = `bitwire-preview: ${query.scenario}`;

/** Scrolls the job list and reports its frame times; run from the console in the `many-jobs` scenario. */
function measureScroll(run: ScrollRun): Promise<FrameReport> {
  const viewport = document.querySelector<HTMLElement>(".job-viewport");
  if (viewport === null) {
    throw new Error("measureScroll: the main window's job list is not on this page");
  }
  return measureViewport(viewport, run);
}

function mountWindow(window: PreviewWindow, element: HTMLElement): void {
  const scenario = SCENARIOS[query.scenario];
  const engine = new FakeEngine(scenario, Math.floor(Date.now() / 1000));
  const transport = new FakeTransport(engine, scenario.connection);
  const calls: ShellCalls = [];
  const channel = new BroadcastChannel("bitwire-preview");
  const plugins = scenario.hasPlugins === true ? new FakePlugins() : undefined;
  const { shell, showAdd, sendToAdd, desktop, tray } = createFakeShell({ desktop: scenario.desktop, leftOver: scenario.leftOver, channel, addText: query.text || (scenario.addText?.() ?? ""), refusedNames: query.refused, emptyNames: query.empty, elsewhereNames: query.elsewhere,notUnicodeCounts: query.notUnicode, isPickNotUnicode: query.isPickNotUnicode, updateResult: scenario.updateResult, onOpenWebLink: (url) => plugins?.browserOpened(url), startWithDefaultSettings: (seen) => transport.startWithDefaultSettings(seen), openSettings: (section) => void globalThis.open(previewHref(query, "settings") + (section === undefined ? "" : `&section=${section}`), "_blank") }, calls);
  transport.listen(desktop.hearEngine);
  setInterval(() => engine.tick(Math.floor(Date.now() / 1000)), scenario.progressEveryMs);
  Object.assign(globalThis, { bitwirePreview: { shellCalls: calls, engine, transport, sendToAdd, desktop, tray, measureScroll, plugins, nearlyTooLong: NEARLY_TOO_LONG } });
  const pluginsFor = scenario.hasEnginePlugins === true ? (methods: readonly string[]) => engineGateway(transport, methods) : undefined;
  render(() => {
    const client = createClientSettingsFor(shell);
    if (window === "settings") {
      return <SettingsWindow transport={transport} shell={shell} client={client} plugins={plugins} pluginsFor={pluginsFor} />;
    }
    if (window === "limit") {
      return <LimitWindow transport={transport} shell={shell} />;
    }
    if (window === "add") {
      return <AddWindow transport={transport} shell={shell} plugins={plugins} pluginsFor={pluginsFor} />;
    }
    if (query.isAddOpen) {
      setTimeout(showAdd, 500);
    }
    return <App transport={transport} shell={shell} client={client} plugins={plugins} pluginsFor={pluginsFor} />;
  }, element);
}

if (query.window === undefined) {
  render(() => <Launcher query={query} />, root);
} else {
  mountWindow(query.window, root);
}
