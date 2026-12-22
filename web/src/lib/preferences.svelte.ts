import { DEFAULTS, readPreferences, type Preferences } from "./options";
import { readSetting, saveSoon } from "./settings";

export const preferences: Preferences = $state({ ...DEFAULTS });

/** Applies a choice at once and saves it. */
export function prefer(change: Partial<Preferences>) {
  Object.assign(preferences, change);
  show();
  saveSoon("preferences", () => JSON.stringify(preferences));
}

export async function loadPreferences() {
  Object.assign(preferences, readPreferences(await readSetting("preferences")));
  show();
}

/** Hands the choices that are only a matter of style to the style sheet. */
function show() {
  const { dataset, style } = document.documentElement;
  dataset.density = preferences.density;
  style.setProperty("--editor-size", `${preferences.fontSize}px`);
  style.setProperty("--editor-font", preferences.font === "system" ? "ui-monospace, Consolas, Menlo, monospace" : "var(--mono)");
}

/** What the server needs to know about a run. It keeps none of this. */
export const runOptions = () => ({
  rowLimit: preferences.rowLimit || null,
  timeoutMs: preferences.timeout ? preferences.timeout * 1000 : null,
  autocommit: preferences.autocommit,
  reconnect: preferences.reconnect,
});
