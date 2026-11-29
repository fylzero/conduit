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

/* ---- Connect over WiFi ---- */

/** The pairing dialog, opened from Settings or the waiting screen. */
export const pairingOpen = ref(false);

/** Turn Connect over WiFi on (if needed) and show the pairing dialog. */
export function startWifiPairing() {
  if (settings.value && !settings.value.connectOverWifi) {
    settings.value.connectOverWifi = true;
    saveSettingsSoon();
  }
  pairingOpen.value = true;
}

/* ---- Offload folders ---- */

export function isOffloadFolder(storage: string, path: string) {
  return settings.value?.offloadFolders.some((f) => f.storage === storage && f.path === path) ?? false;
}

/**
 * Add folders to Offload, or, if every one is already in it, take them out.
 * Used by the toolbar button and the right-click menu.
 */
export function toggleOffloadFolders(storage: string, paths: string[]) {
  if (!settings.value || !paths.length) return;
  const folders = settings.value.offloadFolders;
  const label = paths.length === 1 ? paths[0] : `${paths.length} folders`;
  if (paths.every((p) => isOffloadFolder(storage, p))) {
    settings.value.offloadFolders = folders.filter((f) => !(f.storage === storage && paths.includes(f.path)));
    showToast(`Removed ${label} from Offload.`);
  } else {
    const added = paths.filter((p) => !isOffloadFolder(storage, p)).map((path) => ({ storage, path }));
    settings.value.offloadFolders = [...folders, ...added];
    showToast(`Added ${label} to Offload. ${paths.length === 1 ? "Its" : "Their"} files move to your Mac when you click Offload.`);
  }
  saveSettingsSoon();
}
