import { mount } from "svelte";
import "./app.css";
import App from "./App.svelte";
import { applyTheme, whenEntering } from "./lib/app.svelte";
import { loadLayout } from "./lib/layout.svelte";
import { tabs } from "./lib/tabs.svelte";

applyTheme();
whenEntering.push(loadLayout, () => tabs.load());
mount(App, { target: document.getElementById("app")! });
