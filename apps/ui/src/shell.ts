// What the desktop shell offers beyond the engine.

import { invoke } from "@tauri-apps/api/core";
import { emit } from "@tauri-apps/api/event";

import type { Pasteboard } from "./clipboard/pasteboard";
import { subscribe } from "./engine/tauri";
import { isAttended } from "./notify/notifier";
import type { NotificationShell } from "./notify/types";
import type { ClientSettings } from "./settings/client";
import type { LeftOver } from "./settings/leftOver";
import type { UpdateStatus } from "./update/status";

export interface Shell extends NotificationShell {
  /** The system clipboard (FEATURES F-1.2). */
  clipboard: Pasteboard;
  /** Whether the person is looking at this window: shown, and in front. */
  isAttended(): boolean;
  /** Brings the main window forward, opening it if it is hidden. */
  showMainWindow(): Promise<void>;
  /** Opens the settings window, at `section` when given; rejects with the reason when it can't. */
  openSettings(section?: string): Promise<void>;
  /** The settings window, already open, was asked to show a section. */
  onShowSection(listener: (section: string) => void): () => void;
  /** Asks for a folder, starting in `current`; `null` when cancelled. */
  chooseFolder(current: string): Promise<string | null>;
  /** Tells every window that client settings changed. */
  announceClientSettings(): void;
  onClientSettings(listener: () => void): () => void;
  /** Applies the client settings only the shell can: menu bar and Dock. */
  applySettings(settings: Pick<ClientSettings, "showSpeed" | "alwaysInDock">): void;
  /** Opens a finished job's file with its default app; rejects with the reason when it can't. */
  openJobFile(id: string): Promise<void>;
  /** Shows a finished job's file in the file manager; rejects with the reason when it can't. */
  revealJobFile(id: string): Promise<void>;
  /** Whether the desktop shows tray icons. */
  hasTray(): Promise<boolean>;
  /** Something outside the window asked for the add dialog: the tray menu, or links dropped on the Dock icon. */
  onAddDownload(listener: () => void): () => void;
  /** The text waiting for the add dialog in this window, one entry per line; nothing is waiting afterwards. */
  takeAddText(): Promise<string>;
  /** Closes the add dialog's own window. */
  closeAddWindow(): Promise<void>;
  /** The tray menu asked to see a job. */
  onShowJob(listener: (id: string) => void): () => void;
  /** A notification asked to see jobs. */
  onShowJobs(listener: (ids: string[]) => void): () => void;
  /** The tray menu asked to open a sidebar view, named by its stored key. */
  onShowView(listener: (key: string) => void): () => void;
  /** The window shows the sidebar view with this stored key; the tray counts failures as seen only on Failed. */
  viewShown(key: string): void;
  updateStatus(): Promise<UpdateStatus>;
  onUpdateStatus(listener: (status: UpdateStatus) => void): () => void;
  /** Looks for an update and downloads it; the status tells how it goes. */
  checkForUpdate(): Promise<void>;
  /** Installs the update that is ready and restarts; comes back only when that failed. */
  installUpdate(): Promise<void>;
  /** Shows the engine's data folder in the file manager; rejects with why it could not. */
  revealDataFolder(): Promise<void>;
  /** Sets the refused `config.toml` aside and starts the engine without it; resolves with the file's new name, rejects with why it could not start. */
  startWithDefaultSettings(): Promise<string>;
  /** Shows a file that `startWithDefaultSettings` set aside in the file manager. */
  revealSetAsideSettings(name: string): Promise<void>;
  /** The `config.toml` in the data folder that the engine no longer reads, if any. */
  leftOverSettings(): Promise<LeftOver | null>;
}

const CLIENT_SETTINGS = "client-settings";

export const tauriShell: Shell = {
  clipboard: {
    changeCount: () => invoke<number>("clipboard_change_count"),
    read: () => invoke("clipboard_read"),
    access: () => invoke("clipboard_access"),
  },
  isAttended: () => isAttended(document),
  showMainWindow: () => invoke("show_main_window"),
  onShowJobs: (listener) => subscribe("show-jobs", listener),
  notify: (notification) => invoke("notify", { notification }),
  onNotificationActivated: (listener) => subscribe("notification-activated", listener),
  notificationPermission: () => invoke("notification_permission"),
  openNotificationSettings: () => invoke("open_notification_settings"),
  openSettings: (section) => invoke("open_settings", { section }),
  onShowSection: (listener) => subscribe("show-section", listener),
  chooseFolder: (current) => invoke<string | null>("choose_folder", { current }),
  announceClientSettings: () => void emit(CLIENT_SETTINGS),
  onClientSettings: (listener) => subscribe(CLIENT_SETTINGS, listener),
  applySettings: ({ showSpeed, alwaysInDock }) => void invoke("apply_shell_settings", { showSpeed, alwaysInDock }),
  openJobFile: (id) => invoke("open_job_file", { id }),
  revealJobFile: (id) => invoke("reveal_job_file", { id }),
  hasTray: () => invoke<boolean>("has_tray"),
  onAddDownload: (listener) => subscribe("add-download", listener),
  takeAddText: () => invoke<string>("take_add_text"),
  closeAddWindow: () => invoke("close_add"),
  onShowJob: (listener) => subscribe("show-job", listener),
  onShowView: (listener) => subscribe("show-view", listener),
  viewShown: (key) => void invoke("view_shown", { key }),
  updateStatus: () => invoke<UpdateStatus>("update_status"),
  onUpdateStatus: (listener) => subscribe("update-status", listener),
  checkForUpdate: () => invoke("update_check"),
  installUpdate: () => invoke("update_install"),
  revealDataFolder: () => invoke("reveal_data_folder"),
  startWithDefaultSettings: async () => {
    const started = await invoke<{ savedAs: string }>("engine_start_with_default_settings");
    return started.savedAs;
  },
  revealSetAsideSettings: (name) => invoke("reveal_set_aside_settings", { name }),
  leftOverSettings: () => invoke<LeftOver | null>("left_over_settings"),
};
