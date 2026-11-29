import { computed, ref, watch } from "vue";
import type { Router } from "vue-router";

/**
 * Settings and the Change Log open as closable tabs, like Lockshot's.
 * There is no Files tab: the file browser shows when no tab is open.
 */
export type TabId = "settings" | "changelog";

export const TAB_INFO: Record<TabId, { title: string; icon: string }> = {
  settings: { title: "Settings", icon: "settings" },
  changelog: { title: "Change Log", icon: "document" },
};

/** Open tabs, in the order they were opened. */
const open = ref<TabId[]>([]);
/** Which settings section each visit left off on. */
let lastSettingsPath = "/settings/general";

function tabFor(path: string): TabId | null {
  if (path.startsWith("/settings")) return "settings";
  if (path.startsWith("/changelog")) return "changelog";
  return null;
}

export function useTabs(router: Router) {
  const route = router.currentRoute;
  const active = computed(() => tabFor(route.value.path));
  const tabs = computed(() => open.value.map((id) => ({ id, ...TAB_INFO[id] })));

  function activate(id: TabId) {
    void router.push(id === "settings" ? lastSettingsPath : "/changelog");
  }

  /** Close a tab; if it was showing, show the tab to its left, or the files. */
  function close(id: TabId) {
    const index = open.value.indexOf(id);
    if (index === -1) return;
    const wasActive = active.value === id;
    open.value = open.value.filter((t) => t !== id);
    if (!wasActive) return;
    const next = open.value[Math.max(0, index - 1)];
    if (next) activate(next);
    else void router.push("/");
  }

  return { tabs, active, activate, close };
}

/** Keep the open tabs in step with the route, however it got there. */
export function trackTabs(router: Router) {
  watch(
    () => router.currentRoute.value.path,
    (path) => {
      const tab = tabFor(path);
      if (tab && !open.value.includes(tab)) open.value.push(tab);
      if (tab === "settings") lastSettingsPath = path;
    },
    { immediate: true },
  );
}
