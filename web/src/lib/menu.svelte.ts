import type { IconName } from "./icons";

export interface MenuItem {
  label: string;
  icon?: IconName;
  /** Shown beside the label. The menu does not listen for it. */
  shortcut?: string;
  danger?: boolean;
  disabled?: boolean;
  run: () => void;
}

/** `null` draws a line between groups. */
export type MenuEntry = MenuItem | null;

export interface OpenMenu {
  title: string;
  /** Muted text after the title. */
  note?: string;
  entries: MenuEntry[];
  x: number;
  y: number;
}

export const menu = $state<{ open: OpenMenu | null }>({ open: null });

/** Opens a menu where the pointer is, or below an element. */
export function openMenu(at: { x: number; y: number } | Element, title: string, entries: MenuEntry[], note?: string) {
  let { x, y } = { x: 0, y: 0 };
  if (at instanceof Element) {
    const box = at.getBoundingClientRect();
    [x, y] = [box.left, box.bottom + 4];
  } else ({ x, y } = at);
  menu.open = { title, note, entries, x, y };
}
