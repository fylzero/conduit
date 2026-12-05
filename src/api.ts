import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { ToastPosition } from "./toastPosition";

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
  /** Connected over WiFi (wireless debugging) rather than USB. */
  wifi: boolean;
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
/** Stops a download or an offload at the next chunk. */
export const cancelDownload = () => invoke<void>("cancel_download");
/** Read the offload folders and check space; copies and deletes nothing. */
export const planOffload = () => invoke<OffloadPlan>("plan_offload");
/** Carry out the last plan: copy, check, then remove each file from the phone. */
export const runOffload = () => invoke<OffloadResult>("run_offload");
export const discardOffload = () => invoke<void>("discard_offload");
export const onOffloadProgress = (cb: (p: OffloadProgress) => void): Promise<UnlistenFn> =>
  listen<OffloadProgress>("offload-progress", (e) => cb(e.payload));
export const onProgress = (cb: (p: Progress) => void): Promise<UnlistenFn> =>
  listen<Progress>("download-progress", (e) => cb(e.payload));

/** A phone folder whose files Offload moves to the Mac. */
export interface OffloadFolder {
  /** The storage's name, like "Internal storage". */
  storage: string;
  /** Path from that storage's top, like "DCIM/Camera". */
  path: string;
}

export interface Settings {
  theme: "system" | "light" | "dark";
  /** Where toasts show in the window: one of nine spots. */
  toastPosition: ToastPosition;
  downloadDir: string;
  showHiddenFiles: boolean;
  sidebarWidth: number;
  offloadFolders: OffloadFolder[];
  /** Start at login and open automatically when phone is connected. */
  openOnPlugIn: boolean;
  /** Also find paired phones on the WiFi network (wireless debugging). */
  connectOverWifi: boolean;
  /** Look for a new version at launch and every few hours. */
  autoCheckUpdates: boolean;
}

export interface OffloadFolderPlan extends OffloadFolder {
  /** False if this phone has no such folder. */
  found: boolean;
  files: number;
  bytes: number;
}

export interface OffloadPlan {
  folders: OffloadFolderPlan[];
  files: number;
  bytes: number;
  /** Already on the Mac at the same size: only removed from the phone. */
  alreadyOnMac: number;
  bytesToCopy: number;
  /** Hidden files and folders left alone, like .thumbnails. */
  hiddenSkipped: number;
  dest: string;
  freeBytes: number;
  enoughSpace: boolean;
}

export interface OffloadProgress {
  phase: "scanning" | "moving";
  /** The folder being read, or the file being moved (its phone path). */
  name: string;
  index: number;
  count: number;
  doneBytes: number;
  totalBytes: number;
  /** Files removed from the phone so far. */
  deleted: number;
}

export interface OffloadResult {
  moved: number;
  alreadyOnMac: number;
  /** Copied, but the phone wouldn't delete them; still on the phone. */
  notDeleted: number;
  /** Couldn't be copied; still on the phone. */
  failed: number;
  /** The first thing that went wrong. */
  problem: string | null;
  bytes: number;
  cancelled: boolean;
  dest: string;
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
/** Whether Android File Transfer's plug-in helper is installed. */
export const androidFileTransferAgent = () => invoke<boolean>("android_file_transfer_agent");
export const ensureSettingsFile = () => invoke<string>("ensure_settings_file");

/* ---- Connect over WiFi ---- */

/** Start QR pairing; returns the code as SVG. The result comes as onWifiPaired. */
export const wifiPairQr = () => invoke<string>("wifi_pair_qr");
/** Pair with the six digits from the phone's "Pair device with pairing code" screen. */
export const wifiPairCode = (code: string) => invoke<void>("wifi_pair_code", { code });
export const wifiPairCancel = () => invoke<void>("wifi_pair_cancel");
export const onWifiPaired = (cb: (r: { ok: boolean; message: string }) => void): Promise<UnlistenFn> =>
  listen<{ ok: boolean; message: string }>("wifi-paired", (e) => cb(e.payload));

/** Tauri rejects with a plain string; anything else gets its message. */
export function errorMessage(err: unknown): string {
  if (typeof err === "string") return err;
  if (err instanceof Error) return err.message;
  return String(err);
}
