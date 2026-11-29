<script setup lang="ts">
import { getVersion } from "@tauri-apps/api/app";
import { ref } from "vue";
import { CHANGELOG } from "../changelog";

const currentVersion = ref("");
void getVersion()
  .then((v) => (currentVersion.value = v))
  .catch(() => {});
</script>

<template>
  <div class="changelog-page">
    <div class="changelog-inner">
      <div class="changelog-header">
        <div>
          <h2>Change Log</h2>
          <p class="muted">What shipped in each Conduit release.</p>
        </div>
      </div>
      <article v-for="release in CHANGELOG" :key="release.version" class="changelog-release">
        <header class="changelog-release-head">
          <h3 class="changelog-version">{{ release.version }}</h3>
          <span v-if="release.version === currentVersion" class="changelog-current">Current</span>
          <span class="muted changelog-date">{{ release.date }}</span>
        </header>
        <ul class="changelog-notes">
          <li v-for="note in release.notes" :key="note">{{ note }}</li>
        </ul>
      </article>
    </div>
  </div>
</template>
