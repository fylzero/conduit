import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export interface StorageSummary {
  id: number;
  label: string;
  freeBytes: number;
  capacityBytes: number;
  readOnly: boolean;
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
  index: number;
  count: number;
  name: string;
  done: number;
  total: number;
}

export const connect = () => invoke<DeviceSummary>("connect");
export const disconnect = () => invoke<void>("disconnect");
export const listFolder = (storageId: number, parent: number | null) =>
  invoke<Entry[]>("list_folder", { storageId, parent });
export const download = (items: Pick<Entry, "handle" | "name" | "size">[]) =>
  invoke<string[]>("download", { items });
export const cancelDownload = () => invoke<void>("cancel_download");
export const onProgress = (cb: (p: Progress) => void): Promise<UnlistenFn> =>
  listen<Progress>("download-progress", (e) => cb(e.payload));
