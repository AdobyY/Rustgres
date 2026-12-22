import { readSetting, saveSoon } from "./settings";

const wide = matchMedia("(min-width: 1024px)");

export type Sidebar = "explorer" | "history" | "saved";
const SIDEBARS: Sidebar[] = ["explorer", "history", "saved"];

const FIRST = { editor: 0.42, tree: 280, showTree: true, sidebar: "explorer" as Sidebar, results: true };

/** The panels, remembered between visits. */
export const layout = $state({
  /** `editor` is its share of the height, and `tree` the width of the sidebar in pixels. */
  ...FIRST,
  wide: wide.matches,
  /** Whether the sidebar covers the workspace, where there is no room beside it. */
  overlay: false,
});

wide.addEventListener("change", () => {
  layout.wide = wide.matches;
  layout.overlay = false;
});

export function toggleTree() {
  if (layout.wide) setLayout({ showTree: !layout.showTree });
  else layout.overlay = !layout.overlay;
}

/** Shows one of the sidebar's lists, opening the sidebar when it is closed. */
export function showSidebar(sidebar: Sidebar) {
  setLayout({ sidebar });
  if (!treeShown()) toggleTree();
}

export const toggleResults = () => setLayout({ results: !layout.results });

export const resetLayout = () => setLayout({ ...FIRST });

export const treeShown = () => (layout.wide ? layout.showTree : layout.overlay);

export function setLayout(change: Partial<typeof layout>) {
  Object.assign(layout, change);
  saveSoon("layout", () => {
    const { editor, tree, showTree, sidebar, results } = layout;
    return JSON.stringify({ editor, tree, showTree, sidebar, results });
  });
}

export async function loadLayout() {
  const value = await readSetting("layout");
  try {
    const saved = JSON.parse(value ?? "{}");
    if (saved.editor > 0 && saved.editor < 1) layout.editor = saved.editor;
    if (saved.tree > 1) layout.tree = saved.tree;
    if (typeof saved.showTree === "boolean") layout.showTree = saved.showTree;
    if (typeof saved.results === "boolean") layout.results = saved.results;
    if (SIDEBARS.includes(saved.sidebar)) layout.sidebar = saved.sidebar;
  } catch {
    // The defaults are used instead.
  }
}
