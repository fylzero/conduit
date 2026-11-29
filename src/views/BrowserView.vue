<script setup lang="ts">
/**
 * The phone's storage: the main screen. App.vue keeps it alive behind
 * Settings and the change log, so going there and back keeps your place.
 */
import { computed, nextTick, onMounted, onUnmounted, ref } from "vue";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { ask } from "@tauri-apps/plugin-dialog";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import type { UnlistenFn } from "@tauri-apps/api/event";
import Icon from "../components/Icon.vue";
import * as api from "../api";
import type { DeviceSummary, Entry, Progress, StorageSummary } from "../api";
import { formatDate, formatSize } from "../format";
import { saveSettingsSoon, settings, showToast } from "../store";

const props = defineProps<{ active: boolean }>();

type Crumb = { handle: number | null; name: string };

/**
 * waiting: no phone plugged in (Conduit connects when one appears);
 * error: a phone is there but couldn't be opened, e.g. another app has it.
 */
const status = ref<"connecting" | "waiting" | "error" | "ready">("connecting");
/** Another app holds the phone; retried on a timer since nothing on USB changes when it lets go. */
const busy = computed(() => status.value === "error" && /in use by another app/.test(error.value));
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

/** Selected files and folders, in list order. */
const selectedEntries = computed(() => entries.value.filter((e) => selected.value.has(e.handle)));
const fileCount = computed(() => entries.value.length);
const hiddenCount = computed(() => allEntries.value.length - entries.value.length);

let connecting = false;

async function connect({ quiet = false } = {}) {
  if (connecting) return;
  connecting = true;
  /* Background retries keep the current screen instead of flashing the spinner. */
  if (!quiet) status.value = "connecting";
  try {
    device.value = await api.connect();
    error.value = "";
    status.value = "ready";
    const first = device.value.storages[0];
    if (first) await openStorage(first);
  } catch (e) {
    error.value = String(e);
    status.value = /^No phone found/.test(error.value) ? "waiting" : "error";
  } finally {
    connecting = false;
  }
}

/** The phone went away: back to waiting for one, keeping nothing stale. */
function lost() {
  device.value = null;
  storage.value = null;
  path.value = [];
  allEntries.value = [];
  selected.value = new Set();
  anchor.value = null;
  error.value = "";
  status.value = "waiting";
}

/**
 * Runs every two seconds: shows a locked phone's storage once it's
 * unlocked, and retries while another app holds the phone.
 */
async function poll() {
  if (status.value === "ready" && device.value && !device.value.storages.length) {
    try {
      const storages = await api.refreshStorages();
      if (storages.length && device.value) {
        device.value = { ...device.value, storages };
        await openStorage(storages[0]);
      }
    } catch {
      /* an unplug is reported separately */
    }
  } else if (busy.value) {
    await connect({ quiet: true });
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
    if (/No phone connected|USB|timed out/.test(listError.value)) lost();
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

/** Download files and folders; folders come with everything in them. */
async function startDownload(items: Entry[]) {
  if (!items.length || downloading.value || !storage.value) return;
  downloading.value = true;
  const files = items.filter((e) => !e.isFolder);
  progress.value = {
    phase: items.some((e) => e.isFolder) ? "scanning" : "downloading",
    name: items[0].name,
    index: 0,
    count: files.length,
    doneBytes: 0,
    totalBytes: files.reduce((sum, e) => sum + e.size, 0),
  };
  try {
    const saved = await api.download(storage.value.id, items);
    toastSaved(saved);
  } catch (e) {
    const message = String(e);
    /* Cancelling is the user's choice, not a failure. */
    showToast(message, message.startsWith("Download cancelled") ? "info" : "error");
  } finally {
    downloading.value = false;
    progress.value = null;
  }
}

/** "Saved IMG_0042.jpg to Downloads", with a button to show it in Finder. */
function toastSaved(paths: string[]) {
  if (!paths.length) return;
  const name = (path: string) => path.split("/").pop() ?? path;
  const folder = paths[0].split("/").slice(-2, -1)[0] ?? "your download folder";
  const what = paths.length === 1 ? name(paths[0]) : `${paths.length} items`;
  showToast(`Saved ${what} to ${folder}.`, "info", {
    label: "Show in Finder",
    run: () => void revealItemInDir(paths[paths.length - 1]).catch((e) => showToast(String(e), "error")),
  });
}

const overall = computed(() => {
  const p = progress.value;
  return p && p.totalBytes ? (p.doneBytes / p.totalBytes) * 100 : 0;
});

/* ---- Delete ---- */

function describe(items: Entry[]) {
  if (items.length === 1) {
    const [e] = items;
    return e.isFolder ? `the folder “${e.name}” and everything in it` : `“${e.name}”`;
  }
  const folders = items.filter((e) => e.isFolder).length;
  const files = items.length - folders;
  const parts = [
    folders && `${folders} folder${folders === 1 ? "" : "s"}`,
    files && `${files} file${files === 1 ? "" : "s"}`,
  ].filter(Boolean);
  return parts.join(" and ") + (folders ? ", with everything in the folders" : "");
}

async function deleteItems(items: Entry[]) {
  if (!items.length || downloading.value || !storage.value) return;
  const ok = await ask(`Delete ${describe(items)} from your phone?\n\nThis can't be undone.`, {
    title: items.length === 1 ? `Delete ${items[0].isFolder ? "folder" : "file"}` : `Delete ${items.length} items`,
    kind: "warning",
    okLabel: "Delete",
    cancelLabel: "Cancel",
  }).catch(() => false);
  if (!ok || !storage.value) return;
  try {
    await api.deleteObjects(storage.value.id, items);
    showToast(items.length === 1 ? `Deleted ${items[0].name}.` : `Deleted ${items.length} items.`);
  } catch (e) {
    showToast(String(e), "error");
  }
  await load();
  await refreshUsage();
}

/** Free space changes after a delete; update the sidebar. */
async function refreshUsage() {
  try {
    const storages = await api.refreshStorages();
    if (!device.value) return;
    device.value = { ...device.value, storages };
    storage.value = storages.find((s) => s.id === storage.value?.id) ?? storage.value;
  } catch {
    /* an unplug is reported separately */
  }
}

/* ---- Copy names ---- */

async function copyNames(items: Entry[]) {
  if (!items.length) return;
  try {
    await writeText(items.map((e) => e.name).join("\n"));
    showToast(items.length === 1 ? `Copied “${items[0].name}”.` : `Copied ${items.length} names.`);
  } catch (e) {
    showToast(String(e), "error");
  }
}

/* ---- Right-click menu ---- */

const menu = ref<{ x: number; y: number } | null>(null);
const menuEl = ref<HTMLElement | null>(null);
const menuItems = computed(() => selectedEntries.value);
const menuNoun = computed(() => {
  const items = menuItems.value;
  if (items.length !== 1) return `${items.length} Items`;
  return items[0].isFolder ? "Folder" : "File";
});

/**
 * Right-click a row: outside the selection, that row becomes the selection,
 * like Finder. Right-click empty space (no row): clear the selection, so
 * the menu only offers Reload.
 */
async function openMenu(e: Entry | null, ev: MouseEvent) {
  if (!e) {
    selected.value = new Set();
    anchor.value = null;
  } else if (!selected.value.has(e.handle)) {
    selected.value = new Set([e.handle]);
    anchor.value = e.handle;
  }
  menu.value = { x: ev.clientX, y: ev.clientY };
  window.addEventListener("pointerdown", closeMenuOnOutside, true);
  window.addEventListener("keydown", closeMenuOnEscape, true);
  window.addEventListener("blur", closeMenu);
  /* Keep it inside the window. */
  await nextTick();
  const el = menuEl.value;
  if (!el || !menu.value) return;
  const { width, height } = el.getBoundingClientRect();
  menu.value = {
    x: Math.min(menu.value.x, window.innerWidth - width - 6),
    y: Math.min(menu.value.y, window.innerHeight - height - 6),
  };
}

function closeMenu() {
  menu.value = null;
  window.removeEventListener("pointerdown", closeMenuOnOutside, true);
  window.removeEventListener("keydown", closeMenuOnEscape, true);
  window.removeEventListener("blur", closeMenu);
}

function closeMenuOnOutside(ev: PointerEvent) {
  if (!menuEl.value?.contains(ev.target as Node)) closeMenu();
}

function closeMenuOnEscape(ev: KeyboardEvent) {
  if (ev.key !== "Escape") return;
  ev.preventDefault();
  ev.stopPropagation();
  closeMenu();
}

function fromMenu(action: (items: Entry[]) => unknown) {
  const items = menuItems.value;
  closeMenu();
  void action(items);
}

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
  } else if (ev.metaKey && ev.key === "Backspace") {
    /* ⌘⌫ moves to the Trash in Finder; here it deletes, after asking. */
    ev.preventDefault();
    void deleteItems(selectedEntries.value);
  } else if (ev.key === "Enter" && selected.value.size === 1) {
    const e = entries.value.find((x) => selected.value.has(x.handle));
    if (e) activate(e);
  }
}

const unlisten: UnlistenFn[] = [];
let pollTimer: ReturnType<typeof setInterval> | undefined;
onMounted(async () => {
  window.addEventListener("keydown", onKey);
  unlisten.push(
    await api.onProgress((p) => (progress.value = p)),
    await api.onPhoneConnected(() => {
      if (status.value !== "ready") void connect();
    }),
    await api.onPhoneDisconnected(lost),
  );
  pollTimer = setInterval(() => void poll(), 2000);
  void connect();
});
onUnmounted(() => {
  closeMenu();
  unlisten.forEach((fn) => fn());
  clearInterval(pollTimer);
  window.removeEventListener("keydown", onKey);
});

/* ---- Sidebar width: drag its right edge, double-click to reset ---- */

const SIDEBAR_MIN = 160;
const SIDEBAR_MAX = 360;
const SIDEBAR_DEFAULT = 208;
const clampWidth = (w: number) => Math.round(Math.min(SIDEBAR_MAX, Math.max(SIDEBAR_MIN, w)));

/** While dragging, the live width; otherwise the saved one. */
const dragWidth = ref<number | null>(null);
const sidebarWidth = computed(() => dragWidth.value ?? settings.value?.sidebarWidth ?? SIDEBAR_DEFAULT);
let dragStartX = 0;
let dragStartWidth = 0;

function startResize(event: PointerEvent) {
  if (event.button !== 0) return;
  event.preventDefault();
  dragStartX = event.clientX;
  dragStartWidth = sidebarWidth.value;
  dragWidth.value = dragStartWidth;
  (event.target as HTMLElement).setPointerCapture(event.pointerId);
  document.body.classList.add("is-resizing-x");
}

function onResize(event: PointerEvent) {
  if (dragWidth.value === null) return;
  dragWidth.value = clampWidth(dragStartWidth + event.clientX - dragStartX);
}

function endResize() {
  if (dragWidth.value === null) return;
  saveSidebarWidth(dragWidth.value);
  dragWidth.value = null;
  document.body.classList.remove("is-resizing-x");
}

function saveSidebarWidth(width: number) {
  if (!settings.value || settings.value.sidebarWidth === width) return;
  settings.value.sidebarWidth = width;
  saveSettingsSoon();
}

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
    <template v-else-if="status === 'waiting'">
      <Icon name="phone" class="connect-icon" />
      <h1>Connect your Android phone</h1>
      <p class="message">Plug it in with a USB cable. Conduit opens it as soon as it shows up.</p>
      <ul class="tips">
        <li>Unlock the phone and set USB mode to <b>Transferring files</b>.</li>
        <li>Quit Android File Transfer, Photos and Image Capture if they are open.</li>
      </ul>
    </template>
    <template v-else>
      <Icon name="phone" class="connect-icon" />
      <h1>{{ busy ? "Your phone is in use" : "Couldn't open your phone" }}</h1>
      <p class="message">{{ error }}</p>
      <p v-if="busy" class="message">Conduit keeps trying and opens it once it's free.</p>
      <button v-else class="primary" @click="connect()">Try again</button>
    </template>
  </div>

  <div v-else class="browser-layout" :style="{ '--sidebar-width': `${sidebarWidth}px` }">
    <aside class="sidebar">
      <div
        class="pane-resize"
        :class="{ active: dragWidth !== null }"
        role="separator"
        aria-orientation="vertical"
        aria-label="Resize the sidebar"
        title="Drag to resize. Double-click to reset."
        @pointerdown="startResize"
        @pointermove="onResize"
        @pointerup="endResize"
        @pointercancel="endResize"
        @dblclick="saveSidebarWidth(SIDEBAR_DEFAULT)"
      />
      <div class="device">{{ device?.name }}</div>
      <button
        v-for="s in device?.storages"
        :key="s.id"
        class="storage"
        :class="{ active: storage?.id === s.id }"
        @click="openStorage(s)"
      >
        <span class="storage-head">
          <span class="label ellipsis" :title="s.label">{{ s.label }}</span>
          <Icon :name="s.removable ? 'sdcard' : 'phone'" class="storage-icon" />
        </span>
        <span class="usage">
          <span>{{ Math.round(usedPct(s)) }}% used</span>
          <span>{{ formatSize(s.capacityBytes - s.freeBytes, 1) }} / {{ formatSize(s.capacityBytes) }}</span>
        </span>
        <span class="bar"><span :style="{ width: usedPct(s) + '%' }" /></span>
      </button>
      <p v-if="!device?.storages.length" class="hint">Waiting for access to files…</p>
    </aside>

    <!--
      Connected, but the phone shares no storage. Android answers the same
      way whether it's locked or its USB mode isn't file transfer, so both
      steps are shown. The storage opens on its own once allowed (see poll).
    -->
    <main v-if="!device?.storages.length" class="browser setup">
      <div class="connect">
        <Icon name="phone" class="connect-icon" />
        <h1>Allow access to your phone's files</h1>
        <p class="message">
          {{ device?.name ?? "Your phone" }} is connected but isn't sharing its files yet. On the phone:
        </p>
        <ol class="steps">
          <li>Unlock it.</li>
          <li>Swipe down from the top and tap the <b>USB</b> notification, such as “Charging this device via USB”.</li>
          <li>Choose <b>Transferring files</b> (or <b>File transfer</b>).</li>
          <li>If it asks “Allow access to phone data?”, tap <b>Allow</b>.</li>
        </ol>
        <p class="message small">Your files appear here as soon as the phone allows it.</p>
      </div>
    </main>

    <main v-else class="browser">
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
        <button class="icon-btn" title="Reload (⌘R)" aria-label="Reload" :disabled="loading" @click="load">
          <Icon name="refresh" />
        </button>
        <button
          class="primary"
          :disabled="!selectedEntries.length || downloading"
          :title="selectedEntries.some((e) => e.isFolder) ? 'Folders download with everything in them' : undefined"
          @click="startDownload(selectedEntries)"
        >
          <Icon name="download" />
          Download{{ selectedEntries.length > 1 ? ` ${selectedEntries.length}` : "" }}
        </button>
      </header>

      <div class="list" :class="{ dim: loading }" @scroll="closeMenu" @contextmenu.prevent="openMenu(null, $event)">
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
          @contextmenu.prevent.stop="openMenu(e, $event)"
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
            <template v-if="progress.phase === 'scanning'">
              Looking in {{ progress.name }}… {{ progress.count }} file{{ progress.count === 1 ? "" : "s" }} found
            </template>
            <template v-else>
              {{ progress.count > 1 ? `${progress.index + 1} of ${progress.count}: ` : "" }}{{ progress.name }}
              — {{ formatSize(progress.doneBytes) }} of {{ formatSize(progress.totalBytes) }}
            </template>
          </span>
          <span class="progress"><span :style="{ width: overall + '%' }" /></span>
          <button class="link" @click="api.cancelDownload()">Cancel</button>
        </template>
        <span v-else class="muted">
          {{ fileCount }} item{{ fileCount === 1 ? "" : "s" }}<template v-if="selected.size">, {{ selected.size }} selected</template><template v-if="hiddenCount">, {{ hiddenCount }} hidden</template>
        </span>
      </footer>

      <div
        v-if="menu"
        ref="menuEl"
        class="menu-pop context-menu"
        role="menu"
        :style="{ left: `${menu.x}px`, top: `${menu.y}px` }"
        @contextmenu.prevent
      >
        <template v-if="menuItems.length">
          <button
            class="menu-item"
            type="button"
            role="menuitem"
            :disabled="downloading"
            @click="fromMenu(startDownload)"
          >
            <Icon name="download" />
            <span>Download{{ menuItems.length > 1 ? ` ${menuItems.length} Items` : "" }}</span>
          </button>
          <button class="menu-item" type="button" role="menuitem" @click="fromMenu(copyNames)">
            <Icon name="copy" />
            <span>{{ menuItems.length === 1 ? `Copy ${menuNoun} Name` : "Copy Names" }}</span>
          </button>
          <div class="menu-sep" role="separator" />
        </template>
        <button class="menu-item" type="button" role="menuitem" :disabled="loading" @click="fromMenu(() => load())">
          <Icon name="refresh" />
          <span>Reload</span>
          <kbd>⌘R</kbd>
        </button>
        <template v-if="menuItems.length">
          <div class="menu-sep" role="separator" />
          <button
            class="menu-item danger"
            type="button"
            role="menuitem"
            :disabled="downloading"
            @click="fromMenu(deleteItems)"
          >
            <Icon name="trash" />
            <span>Delete {{ menuNoun }}…</span>
            <kbd>⌘⌫</kbd>
          </button>
        </template>
      </div>
    </main>
  </div>
</template>
