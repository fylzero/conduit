import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export interface StorageSummary {
  id: number;
  label: string;
  freeBytes: number;
  capacityBytes: number;
  readOnly: boolean;
  /** An SD card or USB drive, not the phone's own storage. */
  removable: boolean;
}

export interface DeviceSummary {
  name: string;
  storages: StorageSummary[];
}

export interface Entry {
  handle: number;
  name: string;
  isFolder: boolean;
  size: number;
  modified: string;
}

export interface Progress {
  /** "scanning" while folders are walked, then "downloading". */
  phase: "scanning" | "downloading";
  /** The file being downloaded, or the folder being scanned. */
  name: string;
  /** 0-based file number, and how many files there are (found so far, while scanning). */
  index: number;
  count: number;
  doneBytes: number;
  totalBytes: number;
}

export const connect = () => invoke<DeviceSummary>("connect");
export const disconnect = () => invoke<void>("disconnect");
export const refreshStorages = () => invoke<StorageSummary[]>("refresh_storages");
/** An MTP phone was plugged in while none is connected. */
export const onPhoneConnected = (cb: () => void): Promise<UnlistenFn> => listen("phone-connected", () => cb());
/** The connected phone was unplugged. */
export const onPhoneDisconnected = (cb: () => void): Promise<UnlistenFn> => listen("phone-disconnected", () => cb());
export const listFolder = (storageId: number, parent: number | null) =>
  invoke<Entry[]>("list_folder", { storageId, parent });
/** Download files and folders (folders with everything in them); returns the saved paths. */
export const download = (storageId: number, items: Pick<Entry, "handle" | "name" | "size" | "isFolder">[]) =>
  invoke<string[]>("download", { storageId, items });
/** Delete files and folders on the phone; folders go with everything in them. */
export const deleteObjects = (storageId: number, items: Pick<Entry, "handle" | "isFolder">[]) =>
  invoke<void>("delete_objects", { storageId, items });
export const cancelDownload = () => invoke<void>("cancel_download");
export const onProgress = (cb: (p: Progress) => void): Promise<UnlistenFn> =>
  listen<Progress>("download-progress", (e) => cb(e.payload));

export interface Settings {
  theme: "system" | "light" | "dark";
  downloadDir: string;
  showHiddenFiles: boolean;
  sidebarWidth: number;
}

export interface Bootstrap {
  settings: Settings;
  settingsPath: string;
  defaultDownloadDir: string;
}

export const bootstrap = () => invoke<Bootstrap>("bootstrap");
export const updateSettings = (settings: Settings) => invoke<Settings>("update_settings", { settings });
export const settingsJson = () => invoke<string>("settings_json");
export const applySettingsJson = (raw: string) => invoke<Settings>("apply_settings_json", { raw });
export const importSettingsJson = (path: string) => invoke<string>("import_settings_json", { path });
export const exportSettingsJson = (path: string) => invoke<void>("export_settings_json", { path });
export const ensureSettingsFile = () => invoke<string>("ensure_settings_file");

/** Tauri rejects with a plain string; anything else gets its message. */
export function errorMessage(err: unknown): string {
  if (typeof err === "string") return err;
  if (err instanceof Error) return err.message;
  return String(err);
}
