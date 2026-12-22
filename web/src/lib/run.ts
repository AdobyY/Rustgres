import type { EditorView } from "@codemirror/view";
import { statementAt, type Tab } from "./tabs.svelte";
import { report } from "./app.svelte";

let view: EditorView | undefined;

/** The one editor, so that commands outside it can act on its selection. */
export function useEditor(editor: EditorView | undefined) {
  view = editor;
}

export const focusEditor = () => view?.focus();

/** The selected SQL, or the statement at the cursor. */
export async function currentStatement(tab: Tab): Promise<{ sql: string; base: number } | null> {
  // The text may change while the server splits it.
  const { sql } = tab;
  const { from, to, head } = view?.state.selection.main ?? { from: 0, to: 0, head: 0 };
  if (from !== to) return { sql: sql.slice(from, to), base: from };
  const range = await statementAt(sql, head);
  return range ? { sql: sql.slice(range.start, range.end), base: range.start } : null;
}

export function run(tab: Tab) {
  if (tab.running) return;
  report(
    currentStatement(tab).then((statement) => {
      if (statement) return tab.run(statement.sql, statement.base);
    }),
  );
}

export const runAll = (tab: Tab) => report(tab.run(tab.sql, 0));
