import { api, request } from "./api";
import { report } from "./app.svelte";

const DELAY = 300;

/** Settings that changed and are not saved yet, by name. */
const waiting = new Map<string, { value: () => string; timer: ReturnType<typeof setTimeout> }>();

/** Saves a setting after a short pause, so that dragging does not save every step. */
export function saveSoon(name: string, value: () => string) {
  clearTimeout(waiting.get(name)?.timer);
  const timer = setTimeout(() => {
    waiting.delete(name);
    report(api("PUT", path(name), { value: value() }));
  }, DELAY);
  waiting.set(name, { value, timer });
}

/** Returns what was saved, or `null`. */
export const readSetting = async (name: string) => (await api<{ value: string | null }>("GET", path(name))).value;

const path = (name: string) => `/settings/${encodeURIComponent(name)}`;

// A change made just before the page closes is sent while it does.
addEventListener("pagehide", () => {
  for (const [name, { value, timer }] of waiting) {
    clearTimeout(timer);
    request("PUT", path(name), { value: value() }, { keepalive: true }).catch(() => {});
  }
  waiting.clear();
});
