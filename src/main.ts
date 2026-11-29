import { createApp } from "vue";
import "@fontsource/jetbrains-mono/latin-400.css";
import "./styles.css";
import "./theme";
import App from "./App.vue";
import { router } from "./router";

createApp(App).use(router).mount("#app");
