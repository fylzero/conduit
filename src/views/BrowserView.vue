<script setup lang="ts">
/**
 * The phone's storage: the main screen. App.vue keeps it alive behind
 * Settings and the change log, so going there and back keeps your place.
 */
import { computed, onMounted, onUnmounted, ref } from "vue";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import type { UnlistenFn } from "@tauri-apps/api/event";
import Icon from "../components/Icon.vue";
import * as api from "../api";
import type { DeviceSummary, Entry, Progress, StorageSummary } from "../api";
import { formatDate, formatSize } from "../format";
import { settings } from "../store";

const props = defineProps<{ active: boolean }>();

type Crumb = { handle: number | null; name: string };

const status = ref<"connecting" | "error" | "ready">("connecting");
const error = ref("");
const device = ref<DeviceSummary | null>(null);
const storage = ref<StorageSummary | null>(null);
const path = ref<Crumb[]>([]);
const allEntries = ref<Entry[]>([]);
/* Dot-files are hidden unless Show hidden files is on. */
const entries = computed(() =>
  settings.value?.showHiddenFiles ? allEntries.value : allEntries.value.filter((e) => !e.name.startsWith(".")),
);
const loading = ref(false);
const listError = ref("");
const selected = ref(new Set<number>());
const anchor = ref<number | null>(null);
const progress = ref<Progress | null>(null);
const downloading = ref(false);
const saved = ref<string[]>([]);
const notice = ref("");

const selectedFiles = computed(() =>
  entries.value.filter((e) => selected.value.has(e.handle) && !e.isFolder),
);
const fileCount = computed(() => entries.value.length);
const hiddenCount = computed(() => allEntries.value.length - entries.value.length);

async function connect() {
  status.value = "connecting";
  error.value = "";
  try {
    device.value = await api.connect();
    status.value = "ready";
    const first = device.value.storages[0];
    if (first) await openStorage(first);
  } catch (e) {
    error.value = String(e);
    status.value = "error";
  }
}

async function openStorage(s: StorageSummary) {
  storage.value = s;
  path.value = [{ handle: null, name: s.label }];
  await load();
}

async function load() {
  if (!storage.value) return;
  loading.value = true;
  listError.value = "";
  selected.value = new Set();
  anchor.value = null;
  try {
    const parent = path.value[path.value.length - 1].handle;
    allEntries.value = await api.listFolder(storage.value.id, parent);
  } catch (e) {
    allEntries.value = [];
    listError.value = String(e);
    if (/No phone connected|USB|timed out/.test(listError.value)) {
      error.value = listError.value;
      status.value = "error";
    }
  } finally {
    loading.value = false;
  }
}

function openFolder(e: Entry) {
  path.value = [...path.value, { handle: e.handle, name: e.name }];
  load();
}

function goTo(i: number) {
  if (i === path.value.length - 1) return;
  path.value = path.value.slice(0, i + 1);
  load();
}

function goUp() {
  if (path.value.length > 1) goTo(path.value.length - 2);
}

function select(e: Entry, ev: MouseEvent) {
  const next = new Set(ev.metaKey || ev.shiftKey ? selected.value : []);
  if (ev.shiftKey && anchor.value !== null) {
    const a = entries.value.findIndex((x) => x.handle === anchor.value);
    const b = entries.value.findIndex((x) => x.handle === e.handle);
    for (const x of entries.value.slice(Math.min(a, b), Math.max(a, b) + 1)) next.add(x.handle);
  } else if (ev.metaKey && next.has(e.handle)) {
    next.delete(e.handle);
  } else {
    next.add(e.handle);
    anchor.value = e.handle;
  }
  selected.value = next;
}

function activate(e: Entry) {
  if (e.isFolder) openFolder(e);
  else startDownload([e]);
}

async function startDownload(items: Entry[]) {
  if (!items.length || downloading.value) return;
  downloading.value = true;
  saved.value = [];
  notice.value = "";
  progress.value = { index: 0, count: items.length, name: items[0].name, done: 0, total: items[0].size };
  try {
    saved.value = await api.download(items);
  } catch (e) {
    notice.value = String(e);
  } finally {
    downloading.value = false;
    progress.value = null;
  }
}

const overall = computed(() => {
  const p = progress.value;
  if (!p) return 0;
  const file = p.total ? p.done / p.total : 1;
  return ((p.index + file) / p.count) * 100;
});

function selectAll() {
  selected.value = new Set(entries.value.map((e) => e.handle));
}

function onKey(ev: KeyboardEvent) {
  if (!props.active || status.value !== "ready") return;
  if (ev.metaKey && ev.key === "ArrowUp") {
    ev.preventDefault();
    goUp();
  } else if (ev.metaKey && ev.key === "a") {
    ev.preventDefault();
    selectAll();
  } else if (ev.metaKey && ev.key === "r") {
    ev.preventDefault();
    load();
  } else if (ev.key === "Enter" && selected.value.size === 1) {
    const e = entries.value.find((x) => selected.value.has(x.handle));
    if (e) activate(e);
  }
}

let unlisten: UnlistenFn | undefined;
onMounted(async () => {
  unlisten = await api.onProgress((p) => (progress.value = p));
  window.addEventListener("keydown", onKey);
  connect();
});
onUnmounted(() => {
  unlisten?.();
  window.removeEventListener("keydown", onKey);
});

function usedPct(s: StorageSummary) {
  return s.capacityBytes ? ((s.capacityBytes - s.freeBytes) / s.capacityBytes) * 100 : 0;
}
</script>

<template>
  <div v-if="status !== 'ready'" class="connect">
    <template v-if="status === 'connecting'">
      <div class="spinner" />
      <p>Looking for your phone…</p>
    </template>
    <template v-else>
      <h1>No phone connected</h1>
      <p class="message">{{ error }}</p>
      <ul class="tips">
        <li>Unlock the phone and set USB mode to <b>Transferring files</b>.</li>
        <li>Quit Android File Transfer, Photos and Image Capture if they are open.</li>
      </ul>
      <button class="primary" @click="connect">Try again</button>
    </template>
  </div>

  <div v-else class="browser-layout">
    <aside class="sidebar">
      <div class="device">{{ device?.name }}</div>
      <button
        v-for="s in device?.storages"
        :key="s.id"
        class="storage"
        :class="{ active: storage?.id === s.id }"
        @click="openStorage(s)"
      >
        <span class="label">{{ s.label }}</span>
        <span class="bar"><span :style="{ width: usedPct(s) + '%' }" /></span>
        <span class="free">{{ formatSize(s.freeBytes) }} free of {{ formatSize(s.capacityBytes) }}</span>
      </button>
      <p v-if="!device?.storages.length" class="hint">
        No storage visible. Unlock the phone, then reconnect.
      </p>
      <div class="spacer" />
      <button class="link" @click="connect">Reconnect</button>
    </aside>

    <main class="browser">
      <header class="toolbar">
        <button class="icon-btn" :disabled="path.length < 2" title="Back (⌘↑)" aria-label="Back" @click="goUp">
          <Icon name="back" />
        </button>
        <nav class="crumbs">
          <template v-for="(c, i) in path" :key="i">
            <span v-if="i" class="sep">›</span>
            <button class="crumb" :class="{ current: i === path.length - 1 }" @click="goTo(i)">
              {{ c.name }}
            </button>
          </template>
        </nav>
        <button class="icon-btn" title="Refresh (⌘R)" aria-label="Refresh" :disabled="loading" @click="load">
          <Icon name="refresh" />
        </button>
        <button
          class="primary"
          :disabled="!selectedFiles.length || downloading"
          @click="startDownload(selectedFiles)"
        >
          <Icon name="download" />
          Download{{ selectedFiles.length > 1 ? ` ${selectedFiles.length}` : "" }}
        </button>
      </header>

      <div class="list" :class="{ dim: loading }">
        <div class="row-item head">
          <span>Name</span><span>Date Modified</span><span class="num">Size</span>
        </div>
        <p v-if="listError && !loading" class="hint pad">{{ listError }}</p>
        <p v-else-if="!entries.length && !loading" class="hint pad">This folder is empty.</p>
        <div
          v-for="e in entries"
          :key="e.handle"
          class="row-item"
          :class="{ selected: selected.has(e.handle) }"
          @click="select(e, $event)"
          @dblclick="activate(e)"
        >
          <span class="name">
            <Icon :name="e.isFolder ? 'folder' : 'file'" class="kind" :class="{ folder: e.isFolder }" />
            <span class="ellipsis">{{ e.name }}</span>
          </span>
          <span class="muted">{{ formatDate(e.modified) }}</span>
          <span class="num muted">{{ e.isFolder ? "—" : formatSize(e.size) }}</span>
        </div>
        <div v-if="loading && !entries.length" class="hint pad">Loading…</div>
      </div>

      <footer class="status">
        <template v-if="progress">
          <span class="ellipsis">
            {{ progress.count > 1 ? `${progress.index + 1} of ${progress.count}: ` : "" }}{{ progress.name }}
            — {{ formatSize(progress.done) }} of {{ formatSize(progress.total) }}
          </span>
          <span class="progress"><span :style="{ width: overall + '%' }" /></span>
          <button class="link" @click="api.cancelDownload()">Cancel</button>
        </template>
        <template v-else-if="saved.length">
          <span class="ellipsis">
            Saved {{ saved.length === 1 ? saved[0].split("/").pop() : `${saved.length} files` }} to
            {{ saved[0].split("/").slice(-2, -1)[0] }}
          </span>
          <button class="link" @click="revealItemInDir(saved[saved.length - 1])">Show in Finder</button>
        </template>
        <span v-else-if="notice">{{ notice }}</span>
        <span v-else class="muted">
          {{ fileCount }} item{{ fileCount === 1 ? "" : "s" }}<template v-if="selected.size">, {{ selected.size }} selected</template><template v-if="hiddenCount">, {{ hiddenCount }} hidden</template>
        </span>
      </footer>
    </main>
  </div>
</template>
