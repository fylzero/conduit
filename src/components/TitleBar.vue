<script setup lang="ts">
/**
 * The bar across the top of the window, styled like Lockshot's, Recon's and
 * Shipyard's tab bars. Conduit has no tabs, so it is an empty strip that
 * drags the window, with the version, GitHub and Settings at the right.
 * Clicking the version or the cog again goes back to the file browser.
 */
import { getVersion } from "@tauri-apps/api/app";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { openUrl } from "@tauri-apps/plugin-opener";
import { onBeforeUnmount, onMounted, ref } from "vue";
import { useRoute, useRouter } from "vue-router";
import Icon from "./Icon.vue";
import { isMac } from "../platform";

const route = useRoute();
const router = useRouter();

const GITHUB_URL = "https://github.com/fylzero/conduit";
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

/** Remember which settings section was open last. */
let lastSettings = "/settings/general";

function toggle(target: "settings" | "changelog") {
  if (route.name === target) {
    void router.push("/");
  } else if (target === "settings") {
    void router.push(lastSettings);
  } else {
    void router.push("/changelog");
  }
}

/* Settings… (⌘,) in the app menu: always opens, never toggles closed. */
let unlistenSettings: (() => void) | undefined;
void listen("open-settings", () => {
  if (route.name !== "settings") void router.push(lastSettings);
})
  .then((fn) => (unlistenSettings = fn))
  .catch(() => {
    /* not running in Tauri */
  });

router.afterEach((to) => {
  if (to.name === "settings") lastSettings = to.fullPath;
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
    <div class="tab-list" data-tauri-drag-region />
    <div class="tab-tools">
      <button
        class="tab-version"
        :class="{ active: route.name === 'changelog' }"
        type="button"
        title="Open the change log"
        @click="toggle('changelog')"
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
        :class="{ active: route.name === 'settings' }"
        type="button"
        title="Settings"
        aria-label="Settings"
        @click="toggle('settings')"
      >
        <Icon name="settings" />
      </button>
    </div>
  </div>
</template>
