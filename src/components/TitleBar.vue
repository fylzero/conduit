<script setup lang="ts">
/**
 * The tab bar across the top of the window, styled like Lockshot's, Recon's
 * and Shipyard's. Settings and the Change Log open as closable tabs; with
 * none open it's an empty strip that drags the window. The version, GitHub
 * and Settings sit at the right.
 */
import { getVersion } from "@tauri-apps/api/app";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { openUrl } from "@tauri-apps/plugin-opener";
import { onBeforeUnmount, onMounted, ref } from "vue";
import { useRouter } from "vue-router";
import Icon from "./Icon.vue";
import { isMac } from "../platform";
import { useUpdater } from "../composables/useUpdater";
import { useTabs } from "../tabs";

const router = useRouter();
const { tabs, active, activate, close } = useTabs(router);

const GITHUB_URL = "https://github.com/fylzero/conduit";
const { updateReady, availableVersion, showPrompt } = useUpdater();
const appVersion = ref("");

void getVersion()
  .then((value) => (appVersion.value = value))
  .catch(() => {
    /* not running in Tauri */
  });

async function openGitHub() {
  try {
    await openUrl(GITHUB_URL);
  } catch {
    /* stay quiet if the OS cannot open the URL */
  }
}

/* Settings… (⌘,) in the app menu opens the Settings tab. */
let unlistenSettings: (() => void) | undefined;
void listen("open-settings", () => activate("settings"))
  .then((fn) => (unlistenSettings = fn))
  .catch(() => {
    /* not running in Tauri */
  });

/* On macOS the window buttons sit in the bar's left corner, so the bar leaves
   room for them, except in full screen, where macOS hides them. */
const fullscreen = ref(false);
let unlistenResize: (() => void) | undefined;

async function syncFullscreen() {
  try {
    fullscreen.value = await getCurrentWindow().isFullscreen();
  } catch {
    fullscreen.value = false;
  }
}

onMounted(async () => {
  if (!isMac) return;
  await syncFullscreen();
  try {
    unlistenResize = await getCurrentWindow().onResized(syncFullscreen);
  } catch {
    /* not running in Tauri */
  }
});

onBeforeUnmount(() => {
  unlistenResize?.();
  unlistenSettings?.();
});
</script>

<template>
  <div class="tab-bar" :class="{ 'traffic-lights': isMac && !fullscreen }" data-tauri-drag-region>
    <div class="tab-list" role="tablist" aria-label="Open tabs" data-tauri-drag-region>
      <div
        v-for="tab in tabs"
        :key="tab.id"
        class="tab"
        :class="{ active: active === tab.id }"
        role="tab"
        :aria-selected="active === tab.id"
        @click="activate(tab.id)"
        @auxclick.middle="close(tab.id)"
      >
        <Icon :name="tab.icon" class="tab-icon" />
        <span class="tab-title">{{ tab.title }}</span>
        <button class="tab-close" type="button" :aria-label="`Close ${tab.title}`" @click.stop="close(tab.id)">
          ×
        </button>
      </div>
    </div>
    <div class="tab-tools">
      <button
        v-if="updateReady"
        class="tab-tool update"
        type="button"
        :title="availableVersion ? `Update to v${availableVersion}` : 'Update available'"
        :aria-label="availableVersion ? `Update to v${availableVersion}` : 'Update available'"
        @click="showPrompt"
      >
        <Icon name="download" />
      </button>
      <button
        class="tab-version"
        type="button"
        title="Open the change log"
        @click="activate('changelog')"
      >
        <span class="tab-version-prefix">v</span>{{ appVersion }}
      </button>
      <button
        class="tab-tool"
        type="button"
        title="Open Conduit on GitHub"
        aria-label="Open Conduit on GitHub"
        @click="openGitHub"
      >
        <svg class="tab-tool-github" viewBox="0 0 16 16" aria-hidden="true">
          <path
            d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27s1.36.09 2 .27c1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.01 8.01 0 0 0 16 8c0-4.42-3.58-8-8-8"
          />
        </svg>
      </button>
      <button
        class="tab-tool"
        type="button"
        title="Settings (⌘,)"
        aria-label="Settings"
        @click="activate('settings')"
      >
        <Icon name="settings" />
      </button>
    </div>
  </div>
</template>
