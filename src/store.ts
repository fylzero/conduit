import { reactive, ref, watch } from "vue";
import * as api from "./api";
import type { Settings } from "./api";
import { themePreference } from "./theme";

export const settings = ref<Settings | null>(null);
export const env = reactive({ settingsPath: "", defaultDownloadDir: "" });

export async function loadSettings() {
  const boot = await api.bootstrap();
  env.settingsPath = boot.settingsPath;
  env.defaultDownloadDir = boot.defaultDownloadDir;
  settings.value = boot.settings;
}

watch(
  () => settings.value?.theme,
  (theme) => {
    if (theme) themePreference.value = theme;
  },
);

let saveTimer: ReturnType<typeof setTimeout> | undefined;

/** Save after a short pause, so a run of quick changes is one write. */
export function saveSettingsSoon() {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(async () => {
    if (!settings.value) return;
    try {
      settings.value = await api.updateSettings(settings.value);
    } catch (err) {
      showToast(api.errorMessage(err), "error");
    }
  }, 250);
}

export interface ToastAction {
  label: string;
  run: () => void;
}

export const toast = ref<{ id: number; message: string; kind: "info" | "error"; action?: ToastAction } | null>(null);
let toastTimer: ReturnType<typeof setTimeout> | undefined;

export function showToast(message: string, kind: "info" | "error" = "info", action?: ToastAction) {
  clearTimeout(toastTimer);
  toast.value = { id: Date.now(), message, kind, action };
  /* Errors and toasts with a button stay long enough to act on. */
  toastTimer = setTimeout(() => (toast.value = null), kind === "error" || action ? 8000 : 3500);
}

export function dismissToast() {
  clearTimeout(toastTimer);
  toast.value = null;
}

/* ---- Offload folders ---- */

export function isOffloadFolder(storage: string, path: string) {
  return settings.value?.offloadFolders.some((f) => f.storage === storage && f.path === path) ?? false;
}

/** Add a folder to Offload, or take it out if it's already there. */
export function toggleOffloadFolder(storage: string, path: string) {
  if (!settings.value) return;
  const folders = settings.value.offloadFolders;
  if (isOffloadFolder(storage, path)) {
    settings.value.offloadFolders = folders.filter((f) => !(f.storage === storage && f.path === path));
    showToast(`Removed ${path} from Offload.`);
  } else {
    settings.value.offloadFolders = [...folders, { storage, path }];
    showToast(`Added ${path} to Offload. Its files move to your Mac when you click Offload.`);
  }
  saveSettingsSoon();
}
