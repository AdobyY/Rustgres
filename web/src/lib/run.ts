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
  const { from, to, head } = view?.state.selection.main ?? { from: 0, to: 0, head: 0 };
  if (from !== to) return { sql: tab.sql.slice(from, to), base: from };
  const range = await statementAt(tab.sql, head);
  return range ? { sql: tab.sql.slice(range.start, range.end), base: range.start } : null;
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
