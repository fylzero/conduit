import { createRouter, createWebHashHistory } from "vue-router";

/**
 * The file browser is drawn by App.vue and kept alive, so going to Settings
 * and back never loses your place; its route renders nothing.
 */
const BrowserRoute = { render: () => null };

export const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    { path: "/", name: "browser", component: BrowserRoute },
    { path: "/settings/:section?", name: "settings", component: () => import("./views/SettingsView.vue") },
    { path: "/settings.json", redirect: "/settings/json" },
    { path: "/changelog", name: "changelog", component: () => import("./views/ChangelogView.vue") },
    { path: "/:pathMatch(.*)*", redirect: "/" },
  ],
});
