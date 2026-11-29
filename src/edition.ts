/**
 * True in the Mac App Store edition (VITE_APP_STORE=1, set by
 * tauri.appstore.conf.json). The App Store updates that edition itself, so
 * the GitHub updater's buttons and checks are left out.
 */
export const APP_STORE = import.meta.env.VITE_APP_STORE === "1";
