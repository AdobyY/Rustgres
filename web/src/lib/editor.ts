import { autocompletion, closeBrackets, closeCompletion, closeBracketsKeymap, completionKeymap, type CompletionSource } from "@codemirror/autocomplete";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { PostgreSQL, sql, type SQLNamespace } from "@codemirror/lang-sql";
import { bracketMatching, HighlightStyle, indentOnInput, syntaxHighlighting } from "@codemirror/language";
import { highlightSelectionMatches, searchKeymap } from "@codemirror/search";
import { Compartment, EditorState, StateEffect, StateField, type Extension } from "@codemirror/state";
import {
  Decoration, drawSelection, EditorView, highlightActiveLine, highlightActiveLineGutter, keymap, lineNumbers,
  type DecorationSet,
} from "@codemirror/view";
import { tags } from "@lezer/highlight";

/** Marks the word at an offset as wrong, or clears the mark. */
export const setError = StateEffect.define<number | null>();

const errorField = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(marks, transaction) {
    if (transaction.docChanged) marks = Decoration.none;
    for (const effect of transaction.effects) {
      if (!effect.is(setError)) continue;
      const doc = transaction.state.doc;
      if (effect.value === null || !doc.length) {
        marks = Decoration.none;
        continue;
      }
      // Postgres reports the end of the text for an unfinished statement. Mark its last character.
      const from = Math.min(effect.value, doc.length - 1);
      const line = doc.lineAt(from);
      const word = line.text.slice(from - line.from).match(/^([\p{L}\p{N}_$]+|"[^"]*"|'[^']*')/u);
      const to = Math.min(from + (word?.[0].length || 1), doc.length);
      marks = Decoration.set(Decoration.mark({ class: "cm-sql-error" }).range(from, to));
    }
    return marks;
  },
  provide: (field) => EditorView.decorations.from(field),
});

const highlighting = HighlightStyle.define([
  { tag: [tags.keyword, tags.operatorKeyword, tags.typeName], color: "var(--syntax-keyword)" },
  { tag: [tags.string, tags.special(tags.string)], color: "var(--syntax-string)" },
  { tag: [tags.number, tags.bool, tags.null], color: "var(--syntax-number)" },
  { tag: tags.comment, color: "var(--syntax-comment)", fontStyle: "italic" },
]);

const theme = EditorView.theme({
  "&": { height: "100%", fontSize: "14px" },
  "&.cm-focused": { outline: "none" },
  ".cm-scroller": { fontFamily: "var(--mono)", lineHeight: "1.5" },
  ".cm-content": { caretColor: "var(--text)" },
  ".cm-cursor": { borderLeftColor: "var(--text)", borderLeftWidth: "2px" },
  ".cm-gutters": { background: "var(--bg)", color: "var(--muted)", border: "none" },
  ".cm-activeLine, .cm-activeLineGutter": { background: "color-mix(in srgb, var(--surface) 70%, transparent)" },
  "&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground": {
    background: "var(--selected)",
  },
  ".cm-selectionMatch, &.cm-focused .cm-matchingBracket": { background: "var(--raised)" },
  ".cm-sql-error": { textDecoration: "underline wavy var(--danger)", textUnderlineOffset: "3px" },
  ".cm-panels, .cm-tooltip": { background: "var(--surface)", color: "var(--text)", border: "1px solid var(--border)" },
  ".cm-tooltip-autocomplete > ul > li": { padding: "2px 8px" },
  ".cm-tooltip-autocomplete > ul > li[aria-selected]": { background: "var(--selected)", color: "var(--text)" },
  ".cm-completionDetail": { color: "var(--muted)", fontStyle: "normal" },
  ".cm-textfield": { background: "var(--bg)", border: "1px solid var(--field)" },
  ".cm-button": { background: "transparent", border: "1px solid var(--field)" },
});

export const language = new Compartment();

/** SQL with completion for a schema. `columns` finds the columns of the tables a text mentions. */
export function sqlWith(
  schema: SQLNamespace,
  columns: (text: string) => { column: string; table: string }[],
): Extension {
  const mentioned: CompletionSource = (context) => {
    const word = context.matchBefore(/[\p{L}\p{N}_$]+/u);
    if (!word || context.state.sliceDoc(word.from - 1, word.from) === ".") return null;
    const options = columns(context.state.doc.toString()).map(({ column, table }) => ({
      label: /^[a-z_][a-z0-9_$]*$/.test(column) ? column : `"${column.replaceAll('"', '""')}"`,
      detail: table,
      boost: 1,
    }));
    return { from: word.from, options, validFor: /^[\p{L}\p{N}_$]*$/u };
  };
  return [
    sql({ dialect: PostgreSQL, schema, defaultSchema: "public" }),
    PostgreSQL.language.data.of({ autocomplete: mentioned }),
  ];
}

export function editorState(
  doc: string,
  actions: { run: () => void; runAll: () => void; cancel: () => boolean; changed: (text: string) => void },
) {
  const act = (action: () => void) => (view: EditorView) => {
    closeCompletion(view);
    action();
    return true;
  };
  return EditorState.create({
    doc,
    extensions: [
      keymap.of([
        { key: "Mod-Shift-Enter", run: act(actions.runAll) },
        { key: "Mod-Enter", run: act(actions.run) },
        { key: "Escape", run: actions.cancel },
      ]),
      lineNumbers(),
      highlightActiveLineGutter(),
      highlightActiveLine(),
      history(),
      drawSelection(),
      EditorState.allowMultipleSelections.of(true),
      indentOnInput(),
      bracketMatching(),
      closeBrackets(),
      autocompletion({ icons: false }),
      highlightSelectionMatches(),
      keymap.of([
        ...closeBracketsKeymap, ...completionKeymap, ...searchKeymap, ...historyKeymap, ...defaultKeymap,
        indentWithTab,
      ]),
      syntaxHighlighting(highlighting),
      language.of([]),
      errorField,
      theme,
      EditorView.contentAttributes.of({ "aria-label": "SQL" }),
      EditorView.updateListener.of((update) => {
        if (update.docChanged) actions.changed(update.state.doc.toString());
      }),
    ],
  });
}
