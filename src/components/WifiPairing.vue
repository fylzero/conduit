<script setup lang="ts">
/**
 * Pair a phone for Connect over WiFi: scan a QR code with the phone's
 * Wireless debugging screen, or type the six-digit code it shows.
 */
import { nextTick, onMounted, onUnmounted, ref } from "vue";
import type { UnlistenFn } from "@tauri-apps/api/event";
import Modal from "./Modal.vue";
import Icon from "./Icon.vue";
import * as api from "../api";
import { errorMessage } from "../api";
import { showToast } from "../store";

const emit = defineEmits<{ close: [] }>();

const mode = ref<"qr" | "code">("qr");
const svg = ref("");
/** waiting: for a scan or a code; pairing: talking to the phone. */
const state = ref<"waiting" | "pairing" | "done">("waiting");
const error = ref("");
const code = ref("");
const codeInput = ref<HTMLInputElement | null>(null);

async function newQr() {
  error.value = "";
  state.value = "waiting";
  try {
    svg.value = await api.wifiPairQr();
  } catch (e) {
    error.value = errorMessage(e);
  }
}

async function useCode() {
  mode.value = "code";
  error.value = "";
  void api.wifiPairCancel();
  await nextTick();
  codeInput.value?.focus();
}

function useQr() {
  mode.value = "qr";
  void newQr();
}

async function pairWithCode() {
  if (state.value === "pairing") return;
  state.value = "pairing";
  error.value = "";
  try {
    await api.wifiPairCode(code.value);
    finished();
  } catch (e) {
    state.value = "waiting";
    error.value = errorMessage(e);
  }
}

function finished() {
  state.value = "done";
  showToast("Paired. Conduit opens the phone over WiFi from now on, whenever Wireless debugging is on.");
  setTimeout(() => emit("close"), 1200);
}

let unlisten: UnlistenFn | undefined;
onMounted(async () => {
  unlisten = await api.onWifiPaired((r) => {
    if (mode.value !== "qr") return;
    if (r.ok) finished();
    else {
      error.value = r.message;
      state.value = "waiting";
    }
  });
  await newQr();
});
onUnmounted(() => {
  unlisten?.();
  void api.wifiPairCancel();
});
</script>

<template>
  <Modal title="Pair a phone over WiFi" @close="emit('close')">
    <ol class="pair-steps">
      <li>
        On the phone, open <b>Settings › Developer options</b>. Not there? In <b>Settings › About phone</b>
        (under <b>Software information</b> on Samsung), tap <b>Build number</b> seven times.
      </li>
      <li>
        Turn on <b>Wireless debugging</b>, on the same WiFi network as this Mac. If its Pair options are greyed out,
        turn it off and back on.
      </li>
      <li v-if="mode === 'qr'">Tap <b>Pair device with QR code</b> and scan this:</li>
      <li v-else>Tap <b>Pair device with pairing code</b> and type the six digits here:</li>
    </ol>

    <div v-if="state === 'done'" class="pair-done">
      <Icon name="check" />
      <span>Paired</span>
    </div>
    <template v-else-if="mode === 'qr'">
      <div class="pair-qr" :class="{ busy: !svg }" v-html="svg" />
      <p class="muted pair-note">Waiting for the phone to scan it… The code works once, for five minutes.</p>
    </template>
    <form v-else class="pair-code" @submit.prevent="pairWithCode">
      <input
        ref="codeInput"
        v-model="code"
        inputmode="numeric"
        autocomplete="one-time-code"
        maxlength="6"
        placeholder="123456"
        aria-label="Pairing code"
      />
      <button class="primary" type="submit" :disabled="code.trim().length !== 6 || state === 'pairing'">
        {{ state === "pairing" ? "Pairing…" : "Pair" }}
      </button>
    </form>

    <div v-if="error" class="notice bad">
      <Icon name="info" />
      <div>{{ error }}</div>
    </div>

    <template #actions>
      <button v-if="mode === 'qr'" class="ghost" @click="useCode">Use a pairing code instead</button>
      <button v-else class="ghost" @click="useQr">Use a QR code instead</button>
      <button v-if="mode === 'qr' && error" @click="newQr">New code</button>
      <button @click="emit('close')">{{ state === "done" ? "Done" : "Cancel" }}</button>
    </template>
  </Modal>
</template>
