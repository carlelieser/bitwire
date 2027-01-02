// The desktop shell for the preview: every call resolves, and the ones that
// would open something outside the page are recorded instead.

import type { DefaultStart, Picked, RestoreStart, SettingsTrigger, Shell } from "../shell";
import { createFakeDesktop, type DesktopPlan, type FakeDesktop } from "./fakeDesktop";
import { PACKAGE_PATHS } from "./pluginPackages";
import type { TrayGroup } from "../plugins/tray";
import type { LeftOver } from "../settings/leftOver";
import type { UpdateStatus } from "../update/status";

/** What the shell calls would have done, newest last; read from the console as `bitwirePreview.shellCalls`. */
export type ShellCalls = string[];

export interface ShellDeps {
  leftOver: LeftOver | null;
  channel: Pick<BroadcastChannel, "postMessage" | "addEventListener" | "removeEventListener">;
  openSettings: (section?: string, trigger?: SettingsTrigger) => void;
  /** What a check for updates finds. */
  updateResult: UpdateStatus;
  /** What the system allows the clipboard monitor and the notifications, which the real shell runs itself. */
  desktop: DesktopPlan;
  /** Waiting for the add dialog when the window starts, as when the Dock icon received a drop. */
  addText: string;
  /** Files on another host a start of the app was given, by name, waiting when the window starts; none when absent. */
  refusedNames?: readonly string[];
  /** Lists with no link a start of the app was given, by name, waiting when the window starts; none when absent. */
  emptyNames?: readonly string[];
  /** Lists whose every link is on another host a start of the app was given, by name, waiting when the window starts; none when absent. */
  elsewhereNames?: readonly string[];
  /** For each start, how many of its files had a path that isn't valid text, waiting when the window starts; none when absent. */
  notUnicodeCounts?: readonly number[];
  /** Every folder and file pick answers that the chosen path isn't valid text, as a pick of such a path does. */
  isPickNotUnicode?: boolean;
  /** A link the window asked the browser to open, as a sign-in's. */
  onOpenWebLink?: (url: string) => void;
  /** Start with default settings as the shell decides it, over the windows' shared transport; started at once when absent. */
  startWithDefaultSettings?: (seenGeneration: number) => Promise<DefaultStart>;
}

const CLIENT_SETTINGS = "client-settings";
const SHOW_WELCOME = "show-welcome";
const SETUP_REFUSED = "setup-refused";
const NOT_CHECKED: UpdateStatus = { kind: "idle" };
const FOLDER = "/Users/preview/Downloads/Chosen";
const SET_ASIDE = "config.toml.bak";

export interface FakeShell {
  shell: Shell;
  showAdd: () => void;
  /** The tray, or a notification, asked for a view of the sidebar, or for a job, to be shown. */
  showView: (key: string) => void;
  showJob: (id: string) => void;
  /** The settings window asked for the welcome flow to run again, as its **Run setup again** does. */
  runSetup: () => void;
  /** Something outside the window sent text to the add dialog, as a drop on the Dock icon does. */
  sendToAdd: (text: string) => void;
  desktop: FakeDesktop;
  /** The tray, which the page cannot draw: the Plugins submenu as the window last sent it, and choosing an item of it. */
  tray: FakeTray;
}

export interface FakeTray {
  /** What the real tray would list under **Plugins**. */
  plugins: () => readonly TrayGroup[];
  /** Chooses an item by its label, as a click in the menu does; false when none has it. */
  choose: (label: string) => boolean;
}

/** Each choice offers the next of the preview's packages, so every install review can be seen. */
function packageChooser(): () => string {
  let chosen = 0;
  return () => PACKAGE_PATHS[chosen++ % PACKAGE_PATHS.length] ?? "";
}

export function createFakeShell(deps: ShellDeps, calls: ShellCalls): FakeShell {
  const nextPackage = packageChooser();
  const addListeners = new Set<() => void>();
  const viewListeners = new Set<(key: string) => void>();
  const jobListeners = new Set<(id: string) => void>();
  const setupListeners = new Set<() => void>();
  let waiting = deps.addText;
  const refused = [...(deps.refusedNames ?? [])];
  const empty = [...(deps.emptyNames ?? [])];
  const elsewhere = [...(deps.elsewhereNames ?? [])];
  const notUnicode = [...(deps.notUnicodeCounts ?? [])];
  const picked = (path: string): Picked => (deps.isPickNotUnicode === true ? { kind: "not_unicode" } : { kind: "chosen", path });
  const updateListeners = new Set<(status: UpdateStatus) => void>();
  const announce = (status: UpdateStatus) => updateListeners.forEach((listener) => listener(status));
  const record = (call: string) => void calls.push(call);
  const sendToAdd = (text: string) => {
    waiting = text;
    addListeners.forEach((listener) => listener());
  };
  let trayGroups: TrayGroup[] = [];
  const trayListeners = new Set<(token: string) => void>();
  const tray: FakeTray = {
    plugins: () => trayGroups,
    choose: (label) => {
      const item = trayGroups.flatMap((group) => group.items).find((each) => each.label === label);
      item !== undefined && trayListeners.forEach((listener) => listener(item.token));
      return item !== undefined;
    },
  };
  const desktop = createFakeDesktop({ plan: deps.desktop, record, addInWindow: sendToAdd });
  const shell: Shell = {
    ...desktop.shell,
    openSettings: async (section, trigger) => deps.openSettings(section, trigger),
    onShowSection: () => () => undefined,
    runSetupAgain: async () => (record("runSetupAgain"), deps.channel.postMessage(SHOW_WELCOME)),
    onRunSetup: (listener) => {
      const hear = (event: Event) => (event as MessageEvent).data === SHOW_WELCOME && listener();
      deps.channel.addEventListener("message", hear);
      setupListeners.add(listener);
      return () => (deps.channel.removeEventListener("message", hear), void setupListeners.delete(listener));
    },
    setupState: (open) => record(`setupState ${open}`),
    refuseSetup: () => deps.channel.postMessage(SETUP_REFUSED),
    onSetupRefused: (listener) => {
      const hear = (event: Event) => (event as MessageEvent).data === SETUP_REFUSED && listener();
      deps.channel.addEventListener("message", hear);
      return () => deps.channel.removeEventListener("message", hear);
    },
    chooseFolder: async (current) => (record(`chooseFolder ${current}`), picked(FOLDER)),
    choosePluginPackage: async () => (record("choosePluginPackage"), picked(nextPackage())),
    announceClientSettings: () => deps.channel.postMessage(CLIENT_SETTINGS),
    onClientSettings: (listener) => {
      deps.channel.addEventListener("message", listener);
      return () => deps.channel.removeEventListener("message", listener);
    },
    applySettings: (settings) => record(`applySettings ${JSON.stringify(settings)}`),
    openJobFile: async (id) => record(`openJobFile ${id}`),
    revealJobFile: async (id) => record(`revealJobFile ${id}`),
    openWebLink: async (url) => (record(`openWebLink ${url}`), deps.onOpenWebLink?.(url)),
    hasTray: async () => true,
    onAddDownload: (listener) => (addListeners.add(listener), () => void addListeners.delete(listener)),
    takeAddText: async () => {
      const text = waiting;
      waiting = "";
      return { text, isFromStart: false };
    },
    closeAddWindow: async () => record("closeAddWindow"),
    /** Each name is handed out once, to the first window that asks, as the shell's are. */
    onStartRefused: (listener) => {
      const names = refused.splice(0);
      names.length > 0 && listener(names);
      return () => undefined;
    },
    onStartEmpty: (listener) => {
      const names = empty.splice(0);
      names.length > 0 && listener(names);
      return () => undefined;
    },
    onStartElsewhere: (listener) => {
      const names = elsewhere.splice(0);
      names.length > 0 && listener(names);
      return () => undefined;
    },
    onStartNotUnicode: (listener) => {
      const counts = notUnicode.splice(0);
      counts.length > 0 && listener(counts);
      return () => undefined;
    },
    closeLimitWindow: async () => record("closeLimitWindow"),
    onShowJob: (listener) => (jobListeners.add(listener), () => void jobListeners.delete(listener)),
    onShowView: (listener) => (viewListeners.add(listener), () => void viewListeners.delete(listener)),
    updateStatus: async () => NOT_CHECKED,
    onUpdateStatus: (listener) => (updateListeners.add(listener), () => void updateListeners.delete(listener)),
    checkForUpdate: async () => {
      record("checkForUpdate");
      announce({ kind: "checking" });
      announce(deps.updateResult);
    },
    installUpdate: async () => record("installUpdate"),
    revealDataFolder: async () => record("revealDataFolder"),
    startWithDefaultSettings: async (seenGeneration) => {
      record(`startWithDefaultSettings ${seenGeneration}`);
      return deps.startWithDefaultSettings?.(seenGeneration) ?? { kind: "started", savedAs: SET_ASIDE };
    },
    revealSetAsideSettings: async (name) => record(`revealSetAsideSettings ${name}`),
    restoreBackup: async (seenGeneration) => {
      record(`restoreBackup ${seenGeneration}`);
      return { kind: "started" } satisfies RestoreStart;
    },
    viewShown: (key) => record(`viewShown ${key}`),
    uiInteractive: () => record("uiInteractive"),
    setTrayPlugins: async (groups) => {
      trayGroups = groups;
      record(`setTrayPlugins ${JSON.stringify(groups)}`);
      return groups.flatMap((group) => group.items.map((item) => item.token));
    },
    onTrayPluginAction: (listener) => (trayListeners.add(listener), () => void trayListeners.delete(listener)),
    leftOverSettings: async () => deps.leftOver,
    saveDiagnostics: async () => null,
  };
  const showAdd = () => addListeners.forEach((listener) => listener());
  return { shell, showAdd, showView: (key) => viewListeners.forEach((listener) => listener(key)), showJob: (id) => jobListeners.forEach((listener) => listener(id)), runSetup: () => setupListeners.forEach((listener) => listener()), sendToAdd, desktop, tray };
}
