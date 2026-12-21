// The desktop shell for the preview: every call resolves, and the ones that
// would open something outside the page are recorded instead.

import type { Shell } from "../shell";
import type { LeftOver } from "../settings/leftOver";
import type { UpdateStatus } from "../update/status";

/** What the shell calls would have done, newest last; read from the console as `bitwirePreview.shellCalls`. */
export type ShellCalls = string[];

export interface ShellDeps {
  leftOver: LeftOver | null;
  /** Reaches the preview's other windows. */
  channel: Pick<BroadcastChannel, "postMessage" | "addEventListener" | "removeEventListener">;
  openSettings: () => void;
}

const CLIENT_SETTINGS = "client-settings";
const UP_TO_DATE: UpdateStatus = { kind: "upToDate" };
const FOLDER = "/Users/preview/Downloads/Chosen";
const SET_ASIDE = "config.toml.bak";

export function createFakeShell(deps: ShellDeps, calls: ShellCalls): { shell: Shell; showAdd: () => void } {
  const addListeners = new Set<() => void>();
  const record = (call: string) => void calls.push(call);
  const shell: Shell = {
    openSettings: async () => deps.openSettings(),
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
    onShowJob: () => () => undefined,
    onShowView: () => () => undefined,
    updateStatus: async () => UP_TO_DATE,
    onUpdateStatus: () => () => undefined,
    checkForUpdate: async () => record("checkForUpdate"),
    installUpdate: async () => record("installUpdate"),
    revealDataFolder: async () => record("revealDataFolder"),
    startWithDefaultSettings: async () => (record("startWithDefaultSettings"), SET_ASIDE),
    revealSetAsideSettings: async (name) => record(`revealSetAsideSettings ${name}`),
    viewShown: (key) => record(`viewShown ${key}`),
    leftOverSettings: async () => deps.leftOver,
  };
  return { shell, showAdd: () => addListeners.forEach((listener) => listener()) };
}
