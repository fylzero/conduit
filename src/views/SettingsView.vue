<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import { open, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
import Icon from "../components/Icon.vue";
import JsonEditor from "../components/JsonEditor.vue";
import ToastPositionPicker from "../components/ToastPositionPicker.vue";
import * as api from "../api";
import { errorMessage } from "../api";
import { env, pairingOpen, saveSettingsSoon, settings, showToast } from "../store";
import { THEME_OPTIONS } from "../theme";
import type { ToastPosition } from "../toastPosition";
import { APP_STORE } from "../edition";

const SECTIONS = [
  { id: "general", label: "General", icon: "settings" },
  { id: "appearance", label: "Appearance", icon: "appearance" },
  { id: "json", label: "JSON", icon: "document" },
];

const route = useRoute();
const router = useRouter();
/* Unknown sections fall back to General. */
const section = computed(() => {
  const id = route.params.section as string;
  return SECTIONS.some((s) => s.id === id) ? id : "general";
});

/* Shows a toast where the new spot is, so the choice can be seen right away. */
function setToastPosition(position: ToastPosition) {
  if (!settings.value) return;
  settings.value.toastPosition = position;
  saveSettingsSoon();
  showToast("Toasts will show here.");
}

async function reveal(path: string) {
  try {
    await revealItemInDir(path);
  } catch (err) {
    showToast(errorMessage(err), "error");
  }
}

async function revealSettingsFile() {
  try {
    await reveal(await api.ensureSettingsFile());
  } catch (err) {
    showToast(errorMessage(err), "error");
  }
}

/* ---- General ---- */

/* Android File Transfer's helper also opens on plug-in and grabs the phone. */
const aftAgent = ref(false);
api
  .androidFileTransferAgent()
  .then((found) => (aftAgent.value = found))
  .catch(() => {});

function openLoginItems() {
  void openUrl("x-apple.systempreferences:com.apple.LoginItems-Settings.extension").catch((e) =>
    showToast(errorMessage(e), "error"),
  );
}

async function chooseDownloadDir() {
  const picked = await open({
    title: "Choose the download folder",
    directory: true,
    defaultPath: settings.value?.downloadDir || env.defaultDownloadDir,
  });
  if (typeof picked === "string" && settings.value) {
    settings.value.downloadDir = picked;
    saveSettingsSoon();
  }
}

function resetDownloadDir() {
  if (!settings.value) return;
  settings.value.downloadDir = "";
  saveSettingsSoon();
}

/* ---- Offload ---- */

function removeOffloadFolder(index: number) {
  if (!settings.value) return;
  const [removed] = settings.value.offloadFolders.splice(index, 1);
  saveSettingsSoon();
  if (removed) showToast(`Removed ${removed.path} from Offload.`);
}

/* ---- JSON ---- */

const JSON_FILTERS = [{ name: "JSON", extensions: ["json"] }];
const json = ref("");
const savedJson = ref("");
const jsonError = ref("");
const jsonBusy = ref(false);
const jsonDirty = computed(() => json.value !== savedJson.value);
const jsonErrorLine = computed(() => Number(jsonError.value.match(/^Line (\d+),/)?.[1]) || null);

async function loadJson() {
  try {
    json.value = savedJson.value = await api.settingsJson();
    jsonError.value = "";
  } catch (err) {
    jsonError.value = errorMessage(err);
  }
}

/* Show the latest settings, unless there are edits here to keep. */
watch(
  [section, settings],
  () => {
    if (section.value === "json" && !jsonDirty.value) void loadJson();
  },
  { immediate: true, deep: true },
);

async function saveJson() {
  if (jsonBusy.value || !jsonDirty.value) return;
  jsonBusy.value = true;
  try {
    settings.value = await api.applySettingsJson(json.value);
    await loadJson();
    showToast("Settings saved.");
  } catch (err) {
    jsonError.value = errorMessage(err);
  } finally {
    jsonBusy.value = false;
  }
}

function revertJson() {
  json.value = savedJson.value;
  jsonError.value = "";
}

async function importJson() {
  const picked = await open({ title: "Import settings", multiple: false, filters: JSON_FILTERS });
  if (typeof picked !== "string") return;
  try {
    json.value = await api.importSettingsJson(picked);
    jsonError.value = "";
    showToast("Imported. Look it over, then Save to use it.");
  } catch (err) {
    jsonError.value = errorMessage(err);
  }
}

async function exportJson() {
  const picked = await saveDialog({
    title: "Export settings",
    defaultPath: "conduit-settings.json",
    filters: JSON_FILTERS,
  });
  if (!picked) return;
  try {
    await api.exportSettingsJson(picked);
    showToast(
      jsonDirty.value ? "Exported your saved settings, without the unsaved edits." : "Settings exported.",
      "info",
      { label: "Show in Finder", run: () => void reveal(picked) },
    );
  } catch (err) {
    showToast(errorMessage(err), "error");
  }
}

async function copyJson() {
  try {
    await writeText(json.value);
    showToast("JSON copied.");
  } catch (err) {
    showToast(errorMessage(err), "error");
  }
}

function onJsonKeydown(event: KeyboardEvent) {
  if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "s") {
    event.preventDefault();
    void saveJson();
  }
}
</script>

<template>
  <div v-if="settings" class="settings">
    <nav class="settings-nav">
      <RouterLink
        v-for="s in SECTIONS"
        :key="s.id"
        :to="`/settings/${s.id}`"
        :class="{ active: section === s.id }"
      >
        <Icon :name="s.icon" /> {{ s.label }}
      </RouterLink>
    </nav>

    <div class="settings-body" :class="{ fill: section === 'json' }">
      <!-- General -->
      <template v-if="section === 'general'">
        <h2>General</h2>
        <p class="muted">Where downloads and offloads go, and what the file list shows.</p>

        <div class="card">
          <div class="row">
            <div class="row-label">
              Download folder
              <small>{{ settings.downloadDir || `${env.defaultDownloadDir} (default)` }}</small>
            </div>
            <div class="row-control">
              <button
                v-if="settings.downloadDir"
                class="ghost"
                title="Use the Downloads folder"
                @click="resetDownloadDir"
              >
                <Icon name="reset" />
              </button>
              <button @click="reveal(settings.downloadDir || env.defaultDownloadDir)">Show in Finder</button>
              <button @click="chooseDownloadDir">Choose…</button>
            </div>
          </div>
          <div class="row">
            <div class="row-label">
              Open automatically when phone is connected
              <small>
                Conduit starts at login and opens whenever you plug in a phone.
              </small>
            </div>
            <label class="switch">
              <input v-model="settings.openOnPlugIn" type="checkbox" @change="saveSettingsSoon" />
              <span />
            </label>
          </div>
          <div v-if="settings.openOnPlugIn && aftAgent" class="row">
            <div class="notice warn-inline">
              <Icon name="info" />
              <div>
                Android File Transfer's helper is still installed, so it opens too and fights Conduit for the phone.
                Turn off <b>Android File Transfer Agent</b> in Login Items, or uninstall Android File Transfer.
              </div>
              <button @click="openLoginItems">Open Login Items</button>
            </div>
          </div>
          <div class="row">
            <div class="row-label">
              Connect over WiFi
              <small>
                Also open a paired phone on this WiFi network, through Android's Wireless debugging (Android 11 and
                later). Needs Developer options on the phone. USB is used whenever a cable is plugged in.
              </small>
            </div>
            <label class="switch">
              <input v-model="settings.connectOverWifi" type="checkbox" @change="saveSettingsSoon" />
              <span />
            </label>
          </div>
          <div v-if="settings.connectOverWifi" class="row">
            <div class="row-label">
              Pair a phone
              <small>Once per phone. Afterwards it opens whenever Wireless debugging is on.</small>
            </div>
            <div class="row-control">
              <button @click="pairingOpen = true"><Icon name="wifi" /> Pair…</button>
            </div>
          </div>
          <div v-if="!APP_STORE" class="row">
            <div class="row-label">
              Check for updates automatically
              <small>
                Looks for a new version when Conduit starts and every few hours. You get a notification when one is
                ready, and Conduit asks before installing it.
              </small>
            </div>
            <label class="switch">
              <input v-model="settings.autoCheckUpdates" type="checkbox" @change="saveSettingsSoon" />
              <span />
            </label>
          </div>
          <div class="row">
            <div class="row-label">
              Show hidden files
              <small>Files and folders whose names start with a dot, like .thumbnails.</small>
            </div>
            <label class="switch">
              <input v-model="settings.showHiddenFiles" type="checkbox" @change="saveSettingsSoon" />
              <span />
            </label>
          </div>
        </div>

        <h3 class="settings-sub">Offload</h3>
        <p class="muted settings-note">
          Offload moves every file in these folders into the download folder, in the same folders as on the phone,
          then removes them from the phone. The folders themselves stay. Add one by right-clicking it in your files.
        </p>
        <div class="card">
          <div v-if="!settings.offloadFolders.length" class="row">
            <div class="row-label muted">No folders yet. Right-click a folder and choose Add to Offload.</div>
          </div>
          <div v-for="(f, i) in settings.offloadFolders" :key="`${f.storage}/${f.path}`" class="row">
            <div class="row-label">
              {{ f.path }}
              <small>{{ f.storage }}</small>
            </div>
            <div class="row-control">
              <button
                class="ghost danger icon-only"
                title="Remove from Offload"
                :aria-label="`Remove ${f.path} from Offload`"
                @click="removeOffloadFolder(i)"
              >
                <Icon name="trash" />
              </button>
            </div>
          </div>
        </div>

        <div class="card">
          <div class="row">
            <div class="row-label">
              Settings file
              <small>{{ env.settingsPath }}</small>
            </div>
            <div class="row-control">
              <button @click="revealSettingsFile">Show in Finder</button>
              <button @click="router.push('/settings/json')">Edit JSON</button>
            </div>
          </div>
        </div>
      </template>

      <!-- Appearance -->
      <template v-else-if="section === 'appearance'">
        <h2>Appearance</h2>
        <p class="muted">How Conduit looks.</p>

        <div class="card">
          <div class="row">
            <div class="row-label">
              Theme
              <small>System follows your Mac's light or dark appearance.</small>
            </div>
            <div class="segmented" role="group" aria-label="Theme">
              <button
                v-for="t in THEME_OPTIONS"
                :key="t.id"
                type="button"
                :class="{ active: settings.theme === t.id }"
                :aria-pressed="settings.theme === t.id"
                @click="settings.theme = t.id; saveSettingsSoon()"
              >
                {{ t.label }}
              </button>
            </div>
          </div>
          <div class="row">
            <div class="row-label">
              Toast position
              <small>Where messages like “Copied” pop up in the window.</small>
            </div>
            <ToastPositionPicker :model-value="settings.toastPosition" @update:model-value="setToastPosition" />
          </div>
        </div>
      </template>

      <!-- JSON -->
      <template v-else>
        <div class="json-head">
          <div>
            <h2>JSON</h2>
            <p class="muted json-path" :title="env.settingsPath">{{ env.settingsPath }}</p>
          </div>
          <div class="row-control">
            <button @click="revealSettingsFile">Reveal</button>
            <button @click="importJson"><Icon name="import" /> Import</button>
            <button @click="exportJson"><Icon name="export" /> Export</button>
            <button v-if="jsonDirty" class="ghost" @click="revertJson">Revert</button>
            <button class="primary" :disabled="!jsonDirty || jsonBusy" @click="saveJson">Save</button>
          </div>
        </div>

        <div v-if="jsonError" class="notice bad">
          <Icon name="info" />
          <div><strong>{{ jsonError }}</strong></div>
        </div>

        <div class="json-wrap" @keydown="onJsonKeydown">
          <button class="json-copy" @click="copyJson"><Icon name="copy" /> Copy</button>
          <JsonEditor v-model="json" :error-line="jsonErrorLine" />
        </div>
      </template>
    </div>
  </div>
</template>
