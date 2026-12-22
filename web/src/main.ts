import { mount } from "svelte";
import "@fontsource-variable/inter/wght.css";
import "@fontsource-variable/jetbrains-mono/wght.css";
import "./app.css";
import App from "./App.svelte";
import { app, applyTheme, whenEntered, whenEntering } from "./lib/app.svelte";
import { loadLayout } from "./lib/layout.svelte";
import { loadPreferences, preferences } from "./lib/preferences.svelte";
import { tabs } from "./lib/tabs.svelte";

/** Opens as the settings say. This is not repeated after logging in again. */
let started = false;
function begin() {
  if (started || !app.connections.length) return;
  started = true;
  if (preferences.startup === "connections") app.form = "choose";
  if (preferences.startup === "new" && tabs.visible.length) tabs.open();
}

applyTheme();
whenEntering.push(loadLayout, loadPreferences, () => tabs.load());
whenEntered.push(begin);
mount(App, { target: document.getElementById("app")! });
