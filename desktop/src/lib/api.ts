// Typed wrappers around the Rust commands in src-tauri/src/commands.rs.

import { invoke } from "@tauri-apps/api/core";

export type Theme = "system" | "light" | "dark";
export type RecordingMode = "hold" | "toggle";

export interface DictionaryEntry {
  id: string;
  trigger: string;
  replacement: string;
  isEnabled: boolean;
  matchWholeWord: boolean;
}

export interface Settings {
  theme: Theme;
  hotkey: string;
  /** A second shortcut that works like `hotkey`, or empty. */
  extraHotkey: string;
  recordingMode: RecordingMode;
  language: string;
  inputDevice: string;
  restoreClipboard: boolean;
  /** Type into herdr's focused pane when a terminal is in front. */
  sendToHerdr: boolean;
  alwaysShowPill: boolean;
  showTrayIcon: boolean;
  dictionary: DictionaryEntry[];
  hasCompletedOnboarding: boolean;
}

export interface Status {
  version: string;
  hotkeyError: string | null;
  /** Single-modifier hotkeys, e.g. "Fn". */
  modifierHotkeys: string[];
  /** The hotkey listened for right now; a regular shortcut while Fn & co. aren't allowed. */
  activeHotkey: string | null;
  /** Whether BM Speak may paste and use single-key hotkeys (macOS Accessibility). */
  canSimulateInput: boolean;
}

export interface InputDevice {
  id: string;
  name: string;
  isDefault: boolean;
}

export interface HistoryItem {
  id: string;
  createdAt: number;
  transcript: string;
  durationSecs: number;
  model: string;
  wordCount: number;
}

export type PillState =
  | { phase: "idle" }
  | { phase: "recording"; startedAtMs: number }
  | { phase: "warming" }
  | { phase: "processing"; message: string };

export type PermissionKind = "microphone" | "accessibility";

export interface Permission {
  kind: PermissionKind;
  granted: boolean;
}

export const api = {
  getStatus: () => invoke<Status>("get_status"),
  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings: Settings) => invoke<Settings>("save_settings", { settings }),
  listInputDevices: () => invoke<InputDevice[]>("list_input_devices"),


  getHistory: () => invoke<HistoryItem[]>("get_history"),
  deleteHistoryItem: (id: string) => invoke<void>("delete_history_item", { id }),
  clearHistory: () => invoke<void>("clear_history"),

  toggleDictation: () => invoke<void>("toggle_dictation"),

  getPermissions: () => invoke<Permission[]>("get_permissions"),
  requestPermission: (kind: PermissionKind) => invoke<void>("request_permission", { kind }),
  openPermissionSettings: (kind: PermissionKind) => invoke<void>("open_permission_settings", { kind }),


  openMainWindow: (route?: string) => invoke<void>("open_main_window", { route }),
};

/** Turns a rejected invoke into a readable message. */
export function errorMessage(error: unknown) {
  return typeof error === "string" ? error : error instanceof Error ? error.message : "Noe gikk galt";
}
