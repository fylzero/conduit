<script setup lang="ts">
import { onMounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";

const coreVersion = ref<string | null>(null);

onMounted(async () => {
  coreVersion.value = await invoke<string>("core_version");
});
</script>

<template>
  <main class="empty">
    <h1>Conduit</h1>
    <p>Connect an Android phone with a USB cable.</p>
    <small v-if="coreVersion">mtp-core {{ coreVersion }}</small>
  </main>
</template>
