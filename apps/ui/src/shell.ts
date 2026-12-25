// What the desktop shell offers beyond the engine.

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

/** The client settings only the shell can apply. */
export type ShellSettings = Pick<ClientSettings, "showSpeed" | "alwaysInDock" | "notifyFinished" | "notifyFailed" | "notifyAdded" | "notifyClipboard">;

/** What in a window asked for the settings: the app's own menu (the palette) or `⌘,` / `Ctrl+,`. */
export type SettingsTrigger = "menu" | "shortcut";

/** What a picker gave: the path, or that its name, or the name of a folder above it, isn't valid text, which the shell never rewrites to fit (#617, P-146). */
export type Picked = { kind: "chosen"; path: string } | { kind: "not_unicode" };

/** Asks for a folder, starting in `current`; `null` when cancelled. */
export type FolderPicker = (current: string) => Promise<Picked | null>;

/** Text waiting for the add dialog, one entry per line, and whether a start of the app gave any of it: another program chose that, so it always opens the dialog (FEATURES F-1.3). */
export interface AddText {
  text: string;
  isFromStart: boolean;
}

/**
 * What came of **Start with default settings**, told only to the window that pressed it (#462): started, with the name `config.toml`
 * was given; or nothing done, as a session was already open (`connected`) or the shell's state is newer than the failed start the window showed.
 */
export type DefaultStart = { kind: "started"; savedAs: string } | { kind: "skipped"; reason: "connected" | "newerRefusal" };

export interface Shell {
  /** What the system lets the clipboard monitor do; the shell runs the monitor itself (FEATURES F-1.2). */
  clipboardAccess(): Promise<ClipboardAccess>;
  /** The monitor offers links while the person looks at the main window. */
  onClipboardOffer(listener: (links: CopiedLink[]) => void): () => void;
  /** The monitor can't read the clipboard, with why. */
  onClipboardFailed(listener: (cause: string) => void): () => void;
  /** The system refused to show a notification, with why; told once. */
  onNotificationRefused(listener: (cause: string) => void): () => void;
  /** Tells of jobs the add window added while the main window is hidden, and of `notice`, the window's sentence about the add. */
  notifyAdded(jobs: AddedJob[], notice?: string): void;
  /** Sentences the system would not show as notifications, which say that something was not added: now, and each time the window is shown again. */
  onNotices(listener: (notices: string[]) => void): () => void;
  notificationPermission(): Promise<NotificationPermission>;
  /** Opens the system's notification settings; rejects with the reason when it can't. */
  openNotificationSettings(): Promise<void>;
  /** Opens the settings window, at `section` when given, saying what asked; rejects with the reason when it can't. */
  openSettings(section: string | undefined, trigger: SettingsTrigger): Promise<void>;
  /** The settings window, already open, was asked to show a section. */
  onShowSection(listener: (section: string) => void): () => void;
  /** Brings the main window forward and has it run the welcome flow again; rejects with the reason when it can't. Absent where no desktop shell runs the flow (FEATURES F-5.4). */
  runSetupAgain?(): Promise<void>;
  /** The main window was asked to run the welcome flow again. */
  onRunSetup?(listener: () => void): () => void;
  /** The main window refused to run the flow, as Start failed shows there; the settings window says so. */
  refuseSetup?(): void;
  onSetupRefused?(listener: () => void): () => void;
  /** The main window shows the welcome flow (`true`) or no longer does. While it does, the shell keeps what the tray and the menu ask for, such as Settings or the add dialog, and carries it out when the flow ends (P-103). */
  setupState(open: boolean): void;
  chooseFolder: FolderPicker;
  /** Asks for a plugin package (`.bwx`) to install; `null` when cancelled. */
  choosePluginPackage(): Promise<Picked | null>;
  /** Tells every window that client settings changed. */
  announceClientSettings(): void;
  onClientSettings(listener: () => void): () => void;
  /** Applies the client settings only the shell can: menu bar and Dock. */
  applySettings(settings: ShellSettings): void;
  /** Opens a finished job's file with its default app; rejects with the reason when it can't. */
  openJobFile(id: string): Promise<void>;
  /** Shows a finished job's file in the file manager; rejects with the reason when it can't. */
  revealJobFile(id: string): Promise<void>;
  /** Opens an `http` or `https` address in the default browser; the shell refuses any other, with the reason. */
  openWebLink(url: string): Promise<void>;
  /** Whether the desktop shows tray icons. */
  hasTray(): Promise<boolean>;
  /** Something outside the window asked for the add dialog: the tray menu, or links dropped on the Dock icon. */
  onAddDownload(listener: () => void): () => void;
  /** The text waiting for the add dialog in this window; nothing is waiting afterwards. */
  takeAddText(): Promise<AddText>;
  /** Closes the add dialog's own window. */
  closeAddWindow(): Promise<void>;
  /** Files a start was given on another host, which Bitwire didn't open, by each file's own name, taken only while this window is shown: those waiting as it starts or is shown, then each the shell sends. */
  onStartRefused(listener: (names: string[]) => void): () => void;
  /** Lists of links with no link in them, which a start or a drop on the Dock icon gave and Bitwire didn't open the add dialog for, by each file's own name, taken as `onStartRefused`'s are. */
  onStartEmpty(listener: (names: string[]) => void): () => void;
  /** Lists of links whose every link names a file not on this computer's own drives, which a start or a drop on the Dock icon gave and Bitwire didn't open the add dialog for (P-149), by each file's own name, taken as `onStartRefused`'s are. */
  onStartElsewhere(listener: (names: string[]) => void): () => void;
  /** How many files of each start, second start or drop on the Dock icon had a path that isn't valid text, which Bitwire didn't open (P-151): one count per start or drop, never a path, taken as `onStartRefused`'s are. */
  onStartNotUnicode(listener: (counts: number[]) => void): () => void;
  /** Closes the speed limit window, which the tray's **Custom…** opens. */
  closeLimitWindow(): Promise<void>;
  /** The tray menu asked to see a job. */
  onShowJob(listener: (id: string) => void): () => void;
  /** A notification asked to see jobs, now or before this window started. */
  onShowJobs(listener: (ids: string[]) => void): () => void;
  /** The tray menu asked to open a sidebar view, named by its stored key. */
  onShowView(listener: (key: string) => void): () => void;
  /** The window shows the sidebar view with this stored key; the tray counts failures as seen only on Failed. */
  viewShown(key: string): void;
  /** The actions plugins place in the tray, which the shell lists under **Plugins** while the engine is connected; it checks them again, and answers with the tokens of those it kept. */
  setTrayPlugins(groups: TrayGroup[]): Promise<string[]>;
  /** The tray's **Plugins** menu chose the action with this token. */
  onTrayPluginAction(listener: (token: string) => void): () => void;
  updateStatus(): Promise<UpdateStatus>;
  onUpdateStatus(listener: (status: UpdateStatus) => void): () => void;
  /** Looks for an update and downloads it; the status tells how it goes. */
  checkForUpdate(): Promise<void>;
  /** Installs the update that is ready and restarts; comes back only when that failed. */
  installUpdate(): Promise<void>;
  /** Shows the engine's data folder in the file manager; rejects with why it could not. */
  revealDataFolder(): Promise<void>;
  /** Sets the refused `config.toml` aside and starts the engine without it, unless the shell's state is no longer the failed start of `seenGeneration`; rejects with why it could not start. */
  startWithDefaultSettings(seenGeneration: number): Promise<DefaultStart>;
  /** Shows a file that `startWithDefaultSettings` set aside in the file manager. */
  revealSetAsideSettings(name: string): Promise<void>;
  /** The `config.toml` in the data folder that the engine no longer reads, if any. */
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
