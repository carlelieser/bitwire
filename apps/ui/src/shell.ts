// What the desktop shell offers beyond the engine.

import { invoke } from "@tauri-apps/api/core";
import { emit } from "@tauri-apps/api/event";

import { subscribe } from "./engine/tauri";

export interface Shell {
  openSettings(): Promise<void>;
  /** Asks for a folder, starting in `current`; `null` when cancelled. */
  chooseFolder(current: string): Promise<string | null>;
  /** Tells every window that client settings changed. */
  announceClientSettings(): void;
  onClientSettings(listener: () => void): () => void;
}

const CLIENT_SETTINGS = "client-settings";

export const tauriShell: Shell = {
  openSettings: () => invoke("open_settings"),
  chooseFolder: (current) => invoke<string | null>("choose_folder", { current }),
  announceClientSettings: () => void emit(CLIENT_SETTINGS),
  onClientSettings: (listener) => subscribe(CLIENT_SETTINGS, listener),
};
