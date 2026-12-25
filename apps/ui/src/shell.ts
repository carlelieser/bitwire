import { invoke } from "@tauri-apps/api/core";
import { emit } from "@tauri-apps/api/event";

import { subscribe } from "./engine/tauri";
import { followHeldWhileShown } from "./notify/heldWhileShown";
import { followShownJobs } from "./notify/shownJobs";
import { onWindowShown } from "./notify/windowShown";
import type { AddedJob, ClipboardAccess, CopiedLink, NotificationPermission } from "./notify/types";
import type { TrayGroup } from "./plugins/tray";
import type { ClientSettings } from "./settings/client";
import type { LeftOver } from "./settings/leftOver";
import type { UpdateStatus } from "./update/status";

export type ShellSettings = Pick<ClientSettings, "showSpeed" | "alwaysInDock" | "notifyFinished" | "notifyFailed" | "notifyAdded" | "notifyClipboard">;

/** `menu` is the app's own menu, the palette. */
export type SettingsTrigger = "menu" | "shortcut";

/** The shell never rewrites a path that isn't valid text to fit (#617). */
export type Picked = { kind: "chosen"; path: string } | { kind: "not_unicode" };

export type FolderPicker = (current: string) => Promise<Picked | null>;

/** Text from a start was chosen by another program, so it always opens the dialog (FEATURES F-1.3). */
export interface AddText {
  text: string;
  isFromStart: boolean;
}

/** Told only to the window that pressed **Start with default settings** (#462). */
export type DefaultStart = { kind: "started"; savedAs: string } | { kind: "skipped"; reason: "connected" | "newerRefusal" };

export interface Shell {
  /** The shell runs the clipboard monitor itself (FEATURES F-1.2). */
  clipboardAccess(): Promise<ClipboardAccess>;
  onClipboardOffer(listener: (links: CopiedLink[]) => void): () => void;
  onClipboardFailed(listener: (cause: string) => void): () => void;
  onNotificationRefused(listener: (cause: string) => void): () => void;
  notifyAdded(jobs: AddedJob[], notice?: string): void;
  onNotices(listener: (notices: string[]) => void): () => void;
  notificationPermission(): Promise<NotificationPermission>;
  openNotificationSettings(): Promise<void>;
  openSettings(section: string | undefined, trigger: SettingsTrigger): Promise<void>;
  onShowSection(listener: (section: string) => void): () => void;
  /** Absent where no desktop shell runs the welcome flow (FEATURES F-5.4). */
  runSetupAgain?(): Promise<void>;
  onRunSetup?(listener: () => void): () => void;
  refuseSetup?(): void;
  onSetupRefused?(listener: () => void): () => void;
  /** While the welcome flow shows, the shell holds what the tray and menu ask for until it ends. */
  setupState(open: boolean): void;
  chooseFolder: FolderPicker;
  choosePluginPackage(): Promise<Picked | null>;
  announceClientSettings(): void;
  onClientSettings(listener: () => void): () => void;
  applySettings(settings: ShellSettings): void;
  openJobFile(id: string): Promise<void>;
  revealJobFile(id: string): Promise<void>;
  /** The shell refuses any address but `http` or `https`. */
  openWebLink(url: string): Promise<void>;
  hasTray(): Promise<boolean>;
  onAddDownload(listener: () => void): () => void;
  takeAddText(): Promise<AddText>;
  closeAddWindow(): Promise<void>;
  /** Files a start was given on another host, taken only while this window is shown. */
  onStartRefused(listener: (names: string[]) => void): () => void;
  onStartEmpty(listener: (names: string[]) => void): () => void;
  /** Files whose links all name files off this computer's drives. */
  onStartElsewhere(listener: (names: string[]) => void): () => void;
  /** Counts only, never a path. */
  onStartNotUnicode(listener: (counts: number[]) => void): () => void;
  closeLimitWindow(): Promise<void>;
  onShowJob(listener: (id: string) => void): () => void;
  onShowJobs(listener: (ids: string[]) => void): () => void;
  onShowView(listener: (key: string) => void): () => void;
  /** The tray counts failures as seen only on Failed. */
  viewShown(key: string): void;
  /** The shell checks them again and answers with the tokens of those it kept. */
  setTrayPlugins(groups: TrayGroup[]): Promise<string[]>;
  onTrayPluginAction(listener: (token: string) => void): () => void;
  updateStatus(): Promise<UpdateStatus>;
  onUpdateStatus(listener: (status: UpdateStatus) => void): () => void;
  checkForUpdate(): Promise<void>;
  /** Comes back only when the install failed. */
  installUpdate(): Promise<void>;
  revealDataFolder(): Promise<void>;
  /** Does nothing once the shell's state is newer than the failed start of `seenGeneration`. */
  startWithDefaultSettings(seenGeneration: number): Promise<DefaultStart>;
  revealSetAsideSettings(name: string): Promise<void>;
  leftOverSettings(): Promise<LeftOver | null>;
}

const CLIENT_SETTINGS = "client-settings";

export const tauriShell: Shell = {
  clipboardAccess: () => invoke<ClipboardAccess>("clipboard_access"),
  onClipboardOffer: (listener) => subscribe("clipboard-offer", listener),
  onClipboardFailed: (listener) => subscribe("clipboard-failed", listener),
  onNotificationRefused: (listener) => subscribe("notification-refused", listener),
  notifyAdded: (jobs, notice) => void invoke("notify_added", { jobs, notice }),
  onNotices: (listener) =>
    followShownJobs(
      {
        listen: (heard) => {
          const stops = [subscribe("notices-waiting", heard), onWindowShown(heard)];
          return () => stops.forEach((stop) => stop());
        },
        take: () => invoke<string[]>("take_unshown_notices"),
      },
      listener,
    ),
  onShowJobs: (listener) => followShownJobs({ listen: (heard) => subscribe("show-jobs", heard), take: () => invoke<string[]>("take_shown_jobs") }, listener),
  notificationPermission: () => invoke("notification_permission"),
  openNotificationSettings: () => invoke("open_notification_settings"),
  openSettings: (section, trigger) => invoke("open_settings", { section, trigger }),
  onShowSection: (listener) => subscribe("show-section", listener),
  runSetupAgain: () => invoke("show_welcome"),
  onRunSetup: (listener) => subscribe("show-welcome", listener),
  setupState: (open) => void invoke("setup_state", { open }),
  refuseSetup: () => void emit("setup-refused"),
  onSetupRefused: (listener) => subscribe("setup-refused", listener),
  chooseFolder: (current) => invoke<Picked | null>("choose_folder", { current }),
  choosePluginPackage: () => invoke<Picked | null>("choose_plugin_package"),
  announceClientSettings: () => void emit(CLIENT_SETTINGS),
  onClientSettings: (listener) => subscribe(CLIENT_SETTINGS, listener),
  applySettings: (settings) => void invoke("apply_shell_settings", { settings: shellSettings(settings) }),
  openJobFile: (id) => invoke("open_job_file", { id }),
  revealJobFile: (id) => invoke("reveal_job_file", { id }),
  openWebLink: (url) => invoke("open_web_link", { url }),
  hasTray: () => invoke<boolean>("has_tray"),
  onAddDownload: (listener) => subscribe("add-download", listener),
  takeAddText: () => invoke<AddText>("take_add_text"),
  closeAddWindow: () => invoke("close_add"),
  onStartRefused: (listener) => followHeldWhileShown({ listen: (heard) => subscribe("start-refused", heard), take: () => invoke<string[]>("take_start_refusals") }, listener),
  onStartEmpty: (listener) => followHeldWhileShown({ listen: (heard) => subscribe("start-empty", heard), take: () => invoke<string[]>("take_start_empty") }, listener),
  onStartElsewhere: (listener) => followHeldWhileShown({ listen: (heard) => subscribe("start-elsewhere", heard), take: () => invoke<string[]>("take_start_elsewhere") }, listener),
  onStartNotUnicode: (listener) => followHeldWhileShown({ listen: (heard) => subscribe("start-not-unicode", heard), take: () => invoke<number[]>("take_start_not_unicode") }, listener),
  closeLimitWindow: () => invoke("close_limit"),
  onShowJob: (listener) => subscribe("show-job", listener),
  onShowView: (listener) => subscribe("show-view", listener),
  viewShown: (key) => void invoke("view_shown", { key }),
  setTrayPlugins: (groups) => invoke<string[]>("set_tray_plugins", new TextEncoder().encode(JSON.stringify(groups))),
  onTrayPluginAction: (listener) => subscribe("plugin-action", listener),
  updateStatus: () => invoke<UpdateStatus>("update_status"),
  onUpdateStatus: (listener) => subscribe("update-status", listener),
  checkForUpdate: () => invoke("update_check"),
  installUpdate: () => invoke("update_install"),
  revealDataFolder: () => invoke("reveal_data_folder"),
  startWithDefaultSettings: (seenGeneration) => invoke<DefaultStart>("engine_start_with_default_settings", { seenGeneration }),
  revealSetAsideSettings: (name) => invoke("reveal_set_aside_settings", { name }),
  leftOverSettings: () => invoke<LeftOver | null>("left_over_settings"),
};

/** Only the settings the shell applies, whatever else the object carries. */
function shellSettings(settings: ShellSettings): ShellSettings {
  const { showSpeed, alwaysInDock, notifyFinished, notifyFailed, notifyAdded, notifyClipboard } = settings;
  return { showSpeed, alwaysInDock, notifyFinished, notifyFailed, notifyAdded, notifyClipboard };
}
