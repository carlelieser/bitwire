// What the desktop shell offers beyond the engine.

import { invoke } from "@tauri-apps/api/core";
import { emit } from "@tauri-apps/api/event";

import { subscribe } from "./engine/tauri";
import type { ClientSettings } from "./settings/client";

export interface Shell {
  openSettings(): Promise<void>;
  /** Asks for a folder, starting in `current`; `null` when cancelled. */
  chooseFolder(current: string): Promise<string | null>;
  /** Tells every window that client settings changed. */
  announceClientSettings(): void;
  onClientSettings(listener: () => void): () => void;
  /** Applies the client settings only the shell can: menu bar and Dock. */
  applySettings(settings: Pick<ClientSettings, "showSpeed" | "alwaysInDock">): void;
  /** Whether the desktop shows tray icons. */
  hasTray(): Promise<boolean>;
  /** The tray menu asked for the add dialog. */
  onAddDownload(listener: () => void): () => void;
  /** The tray menu asked to see a job. */
  onShowJob(listener: (id: string) => void): () => void;
}

const CLIENT_SETTINGS = "client-settings";

export const tauriShell: Shell = {
  openSettings: () => invoke("open_settings"),
  chooseFolder: (current) => invoke<string | null>("choose_folder", { current }),
  announceClientSettings: () => void emit(CLIENT_SETTINGS),
  onClientSettings: (listener) => subscribe(CLIENT_SETTINGS, listener),
  applySettings: ({ showSpeed, alwaysInDock }) => void invoke("apply_shell_settings", { showSpeed, alwaysInDock }),
  hasTray: () => invoke<boolean>("has_tray"),
  onAddDownload: (listener) => subscribe("add-download", listener),
  onShowJob: (listener) => subscribe("show-job", listener),
};
