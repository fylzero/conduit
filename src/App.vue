<script setup lang="ts">
import { onBeforeUnmount, onMounted, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import Modal from "./components/Modal.vue";
import TitleBar from "./components/TitleBar.vue";
import WifiPairing from "./components/WifiPairing.vue";
import { trackTabs, useTabs } from "./tabs";
import BrowserView from "./views/BrowserView.vue";
import { errorMessage } from "./api";
import { useUpdater } from "./composables/useUpdater";
import { APP_STORE } from "./edition";
import { dismissToast, loadSettings, pairingOpen, settings, showToast, toast } from "./store";
import { toastLayerClass } from "./toastPosition";

const route = useRoute();
const router = useRouter();
trackTabs(router);
const { active: activeTab, close: closeTab } = useTabs(router);

/* Escape closes the Settings or Change Log tab, unless it's for a text field. */
function onKeydown(event: KeyboardEvent) {
  if (event.key !== "Escape" || !activeTab.value) return;
  if ((event.target as HTMLElement | null)?.closest("input, textarea, select")) return;
  event.preventDefault();
  closeTab(activeTab.value);
}

/** ⌘W from the menu: close the active tab, or the window when none is open. */
function closeTabOrWindow() {
  if (activeTab.value) closeTab(activeTab.value);
  else void getCurrentWindow().close();
}

let unlistenClose: UnlistenFn | undefined;
let unlistenCheckForUpdates: UnlistenFn | undefined;
let stopAutoChecks: (() => void) | undefined;

const {
  status: updateStatus,
  statusText: updateStatusText,
  currentVersion,
  availableVersion,
  busy: updateBusy,
  promptOpen: updatePromptOpen,
  checkForUpdates,
  installUpdate,
  dismissPrompt,
  startAutoChecks,
} = useUpdater();

/** Check for Updates… in the Conduit menu: always answers, even when up to date. */
async function onMenuCheckForUpdates() {
  await checkForUpdates({ prompt: true });
  if (updateStatus.value === "up-to-date") showToast("You're on the latest version.");
  else if (updateStatus.value === "error") showToast(updateStatusText.value, "error");
}

/* Automatic checks start once settings say whether they're wanted. */
watch(
  () => settings.value !== null,
  (loaded) => {
    if (loaded && !stopAutoChecks && !APP_STORE) stopAutoChecks = startAutoChecks(() => settings.value?.autoCheckUpdates ?? true);
  },
);

function onContextMenu(event: MouseEvent) {
  /* The webview's default menu (Reload, Inspect) only gets in the way. */
  if (!(event.target as HTMLElement | null)?.closest("input, textarea")) event.preventDefault();
}

onMounted(async () => {
  window.addEventListener("keydown", onKeydown);
  window.addEventListener("contextmenu", onContextMenu);
  unlistenClose = await listen("close-tab-or-window", closeTabOrWindow).catch(() => undefined);
  unlistenCheckForUpdates = await listen("check-for-updates", () => void onMenuCheckForUpdates()).catch(
    () => undefined,
  );
  try {
    await loadSettings();
  } catch (err) {
    showToast(`Could not load settings: ${errorMessage(err)}`, "error");
  }
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", onKeydown);
  window.removeEventListener("contextmenu", onContextMenu);
  unlistenClose?.();
  unlistenCheckForUpdates?.();
  stopAutoChecks?.();
});
</script>

<template>
  <div class="shell">
    <TitleBar />
    <main class="content">
      <BrowserView v-show="route.name === 'browser'" :active="route.name === 'browser'" />
      <RouterView v-if="settings && route.name !== 'browser'" />
    </main>

    <WifiPairing v-if="pairingOpen" @close="pairingOpen = false" />

    <Modal v-if="updatePromptOpen" title="Update available" @close="updateBusy ? undefined : dismissPrompt()">
      <p>Conduit {{ availableVersion }} is available. You have {{ currentVersion }}.</p>
      <p
        v-if="updateStatus === 'downloading' || updateStatus === 'installing' || updateStatus === 'error'"
        class="muted"
        :class="{ 'update-error': updateStatus === 'error' }"
      >
        {{ updateStatusText }}
      </p>
      <template #actions>
        <button class="ghost" type="button" :disabled="updateBusy" @click="dismissPrompt">Later</button>
        <button class="primary" type="button" :disabled="updateBusy" @click="installUpdate">
          Install and restart
        </button>
      </template>
    </Modal>

    <div class="toast-layer" :class="toastLayerClass(settings?.toastPosition)" aria-live="polite">
      <Transition name="toast">
        <div v-if="toast" :key="toast.id" class="toast" :class="{ error: toast.kind === 'error' }">
          <span>{{ toast.message }}</span>
          <button v-if="toast.action" class="toast-action" type="button" @click="toast.action.run(); dismissToast()">
            {{ toast.action.label }}
          </button>
          <button class="toast-close" type="button" aria-label="Dismiss" @click="dismissToast">
            <svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
              <path
                d="M3.72 3.72a.75.75 0 0 1 1.06 0L8 6.94l3.22-3.22a.75.75 0 1 1 1.06 1.06L9.06 8l3.22 3.22a.75.75 0 1 1-1.06 1.06L8 9.06l-3.22 3.22a.75.75 0 0 1-1.06-1.06L6.94 8 3.72 4.78a.75.75 0 0 1 0-1.06Z"
              />
            </svg>
          </button>
        </div>
      </Transition>
    </div>
  </div>
</template>
