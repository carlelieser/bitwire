// The desktop shell for the preview: every call resolves, and the ones that
// would open something outside the page are recorded instead.

import type { Shell } from "../shell";
import type { FakeDesktop } from "./fakeDesktop";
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
  /** The clipboard and the notification center. */
  desktop: FakeDesktop;
  /** Waiting for the add dialog when the window starts, as when the Dock icon received a drop. */
  addText: string;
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
}

export function createFakeShell(deps: ShellDeps, calls: ShellCalls): FakeShell {
  const addListeners = new Set<() => void>();
  let waiting = deps.addText;
  const updateListeners = new Set<(status: UpdateStatus) => void>();
  const announce = (status: UpdateStatus) => updateListeners.forEach((listener) => listener(status));
  const record = (call: string) => void calls.push(call);
  const showJobsListeners = new Set<(ids: string[]) => void>();
  const shell: Shell = {
    clipboard: deps.desktop.clipboard,
    ...deps.desktop.notifications,
    isAttended: deps.desktop.isAttended,
    showMainWindow: async () => record("showMainWindow"),
    onShowJobs: (listener) => (showJobsListeners.add(listener), () => void showJobsListeners.delete(listener)),
    openSettings: async (section) => deps.openSettings(section),
    onShowSection: () => () => undefined,
    chooseFolder: async (current) => (record(`chooseFolder ${current}`), FOLDER),
    announceClientSettings: () => deps.channel.postMessage(CLIENT_SETTINGS),
    onClientSettings: (listener) => {
      deps.channel.addEventListener("message", listener);
      return () => deps.channel.removeEventListener("message", listener);
    },
    applySettings: (settings) => record(`applySettings ${JSON.stringify(settings)}`),
    openJobFile: async (id) => record(`openJobFile ${id}`),
    revealJobFile: async (id) => record(`revealJobFile ${id}`),
    hasTray: async () => true,
    onAddDownload: (listener) => (addListeners.add(listener), () => void addListeners.delete(listener)),
    takeAddText: async () => {
      const text = waiting;
      waiting = "";
      return text;
    },
    closeAddWindow: async () => record("closeAddWindow"),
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
  const sendToAdd = (text: string) => {
    waiting = text;
    showAdd();
  };
  return { shell, showAdd, sendToAdd };
}
