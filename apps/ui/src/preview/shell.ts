// The desktop shell for the preview: every call resolves, and the ones that
// would open something outside the page are recorded instead.

import type { Shell } from "../shell";
import { createFakeDesktop, type DesktopPlan, type FakeDesktop } from "./fakeDesktop";
import { PACKAGE_PATHS } from "./pluginPackages";
import type { LeftOver } from "../settings/leftOver";
import type { UpdateStatus } from "../update/status";

/** What the shell calls would have done, newest last; read from the console as `bitwirePreview.shellCalls`. */
export type ShellCalls = string[];

export interface ShellDeps {
  leftOver: LeftOver | null;
  /** Reaches the preview's other windows. */
  channel: Pick<BroadcastChannel, "postMessage" | "addEventListener" | "removeEventListener">;
  openSettings: (section?: string) => void;
  /** What a check for updates finds. */
  updateResult: UpdateStatus;
  /** What the system allows the clipboard monitor and the notifications, which the real shell runs itself. */
  desktop: DesktopPlan;
  /** Waiting for the add dialog when the window starts, as when the Dock icon received a drop. */
  addText: string;
  /** A link the window asked the browser to open, as a sign-in's. */
  onOpenWebLink?: (url: string) => void;
}

const CLIENT_SETTINGS = "client-settings";
const NOT_CHECKED: UpdateStatus = { kind: "idle" };
const FOLDER = "/Users/preview/Downloads/Chosen";
const SET_ASIDE = "config.toml.bak";

export interface FakeShell {
  shell: Shell;
  /** The tray asked for the add dialog. */
  showAdd: () => void;
  /** Something outside the window sent text to the add dialog, as a drop on the Dock icon does. */
  sendToAdd: (text: string) => void;
  /** The clipboard monitor and the notification center. */
  desktop: FakeDesktop;
}

/** Each choice offers the next of the preview's packages, so every install review can be seen. */
function packageChooser(): () => string {
  let chosen = 0;
  return () => PACKAGE_PATHS[chosen++ % PACKAGE_PATHS.length] ?? "";
}

export function createFakeShell(deps: ShellDeps, calls: ShellCalls): FakeShell {
  const nextPackage = packageChooser();
  const addListeners = new Set<() => void>();
  let waiting = deps.addText;
  const updateListeners = new Set<(status: UpdateStatus) => void>();
  const announce = (status: UpdateStatus) => updateListeners.forEach((listener) => listener(status));
  const record = (call: string) => void calls.push(call);
  const sendToAdd = (text: string) => {
    waiting = text;
    addListeners.forEach((listener) => listener());
  };
  const desktop = createFakeDesktop({ plan: deps.desktop, record, addInWindow: sendToAdd });
  const shell: Shell = {
    ...desktop.shell,
    openSettings: async (section) => deps.openSettings(section),
    onShowSection: () => () => undefined,
    chooseFolder: async (current) => (record(`chooseFolder ${current}`), FOLDER),
    choosePluginPackage: async () => (record("choosePluginPackage"), nextPackage()),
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
      return text;
    },
    closeAddWindow: async () => record("closeAddWindow"),
    closeLimitWindow: async () => record("closeLimitWindow"),
    onShowJob: () => () => undefined,
    onShowView: () => () => undefined,
    updateStatus: async () => NOT_CHECKED,
    onUpdateStatus: (listener) => (updateListeners.add(listener), () => void updateListeners.delete(listener)),
    checkForUpdate: async () => {
      record("checkForUpdate");
      announce({ kind: "checking" });
      announce(deps.updateResult);
    },
    installUpdate: async () => record("installUpdate"),
    revealDataFolder: async () => record("revealDataFolder"),
    startWithDefaultSettings: async () => (record("startWithDefaultSettings"), SET_ASIDE),
    revealSetAsideSettings: async (name) => record(`revealSetAsideSettings ${name}`),
    viewShown: (key) => record(`viewShown ${key}`),
    leftOverSettings: async () => deps.leftOver,
  };
  const showAdd = () => addListeners.forEach((listener) => listener());
  return { shell, showAdd, sendToAdd, desktop };
}
