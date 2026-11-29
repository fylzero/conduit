<script setup lang="ts">
/**
 * What a download or an offload is doing: the current file, a progress
 * bar, how much is done, the speed and the time left. Shown as a modal over
 * the window while files move (the phone can only do one thing at a time),
 * so it only closes when the transfer ends or is cancelled.
 */
import { computed, ref, watch } from "vue";
import Icon from "./Icon.vue";
import { formatSize } from "../format";

export interface TransferView {
  kind: "download" | "offload";
  /** "Downloading 3 items", "Offloading 2 folders". */
  title: string;
  phase: "scanning" | "moving";
  /** The folder being read, or the file being moved. */
  name: string;
  /** 0-based file number, and how many there are (found so far, while scanning). */
  index: number;
  count: number;
  doneBytes: number;
  totalBytes: number;
  /** Offload only: files removed from the phone so far. */
  deleted?: number;
}

const props = defineProps<{ transfer: TransferView }>();
defineEmits<{ cancel: [] }>();

/* Speed over the last few seconds, so it settles instead of jumping. */
const WINDOW_MS = 4000;
const samples = ref<{ t: number; bytes: number }[]>([]);

watch(
  () => [props.transfer.phase, props.transfer.doneBytes] as const,
  ([phase, bytes], previous) => {
    const now = performance.now();
    if (phase !== "moving" || (previous && bytes < previous[1])) samples.value = [];
    if (phase !== "moving") return;
    samples.value = [...samples.value.filter((s) => now - s.t <= WINDOW_MS), { t: now, bytes }];
  },
  { immediate: true },
);

/** Bytes per second, once there's enough to go on. */
const speed = computed(() => {
  const list = samples.value;
  if (list.length < 2) return 0;
  const first = list[0];
  const last = list[list.length - 1];
  const secs = (last.t - first.t) / 1000;
  return secs >= 0.5 ? (last.bytes - first.bytes) / secs : 0;
});

const percent = computed(() => {
  const t = props.transfer;
  return t.totalBytes ? Math.min(100, (t.doneBytes / t.totalBytes) * 100) : 0;
});

const timeLeft = computed(() => {
  const t = props.transfer;
  if (!speed.value || !t.totalBytes) return "";
  const secs = (t.totalBytes - t.doneBytes) / speed.value;
  if (secs < 5) return "Almost done";
  if (secs < 60) return `About ${Math.ceil(secs / 5) * 5} sec left`;
  if (secs < 3600) return `About ${Math.round(secs / 60)} min left`;
  const h = Math.floor(secs / 3600);
  const m = Math.round((secs % 3600) / 60);
  return `About ${h} hr ${m} min left`;
});

const fileLine = computed(() => {
  const t = props.transfer;
  if (t.phase === "scanning") return `${t.count} file${t.count === 1 ? "" : "s"} found`;
  const n = Math.min(t.index + 1, t.count);
  return t.count > 1 ? `File ${n} of ${t.count}` : "";
});
</script>

<template>
  <Teleport to="body">
    <div class="modal-layer transfer-layer">
      <section
        class="modal transfer"
        :class="{ 'is-offload': transfer.kind === 'offload' }"
        role="dialog"
        aria-modal="true"
        :aria-label="transfer.title"
        aria-live="polite"
      >
        <div class="transfer-head">
          <div class="transfer-icon">
            <div v-if="transfer.phase === 'scanning'" class="spinner small" />
            <Icon v-else :name="transfer.kind === 'offload' ? 'offload' : 'download'" />
          </div>
          <div class="transfer-title">
            <strong class="ellipsis">{{ transfer.title }}</strong>
            <span class="transfer-name ellipsis" :title="transfer.name">
              <template v-if="transfer.phase === 'scanning'">Looking in {{ transfer.name }}…</template>
              <template v-else>{{ transfer.name || "Finishing…" }}</template>
            </span>
          </div>
          <span v-if="transfer.phase === 'moving'" class="transfer-percent">{{ Math.floor(percent) }}%</span>
        </div>

        <div class="transfer-bar" :class="{ indeterminate: transfer.phase === 'scanning' }">
          <span :style="transfer.phase === 'scanning' ? undefined : { width: `${percent}%` }" />
        </div>

        <div class="transfer-stats">
          <span v-if="transfer.phase === 'moving'">
            {{ formatSize(transfer.doneBytes, 1) }} of {{ formatSize(transfer.totalBytes, 1) }}
            <template v-if="speed"> · {{ formatSize(speed, 1) }}/s</template>
          </span>
          <span v-else>Working out what to move…</span>
          <span v-if="timeLeft">{{ timeLeft }}</span>
        </div>

        <div class="transfer-foot">
          <span class="muted">
            {{ fileLine }}
            <template v-if="transfer.kind === 'offload' && transfer.phase === 'moving'">
              · {{ transfer.deleted ?? 0 }} removed from phone
            </template>
          </span>
          <button type="button" @click="$emit('cancel')">Cancel</button>
        </div>
      </section>
    </div>
  </Teleport>
</template>
