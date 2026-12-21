import { api } from "./api";
import { report } from "./app.svelte";

/** Pane sizes, remembered between visits. */
export const layout = $state({
  /** Share of the height given to the editor. */
  editor: 0.4,
  /** Schema tree width in pixels. */
  tree: 260,
  showTree: true,
});

let timer: ReturnType<typeof setTimeout> | undefined;

export function setLayout(change: Partial<typeof layout>) {
  Object.assign(layout, change);
  clearTimeout(timer);
  timer = setTimeout(() => report(api("PUT", "/settings/layout", { value: JSON.stringify(layout) })), 500);
}

export async function loadLayout() {
  const { value } = await api<{ value: string | null }>("GET", "/settings/layout");
  try {
    const saved = JSON.parse(value ?? "{}");
    if (saved.editor > 0 && saved.editor < 1) layout.editor = saved.editor;
    if (saved.tree > 1) layout.tree = saved.tree;
    if (typeof saved.showTree === "boolean") layout.showTree = saved.showTree;
  } catch {
    // The defaults are used instead.
  }
}
