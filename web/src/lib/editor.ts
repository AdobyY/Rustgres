import { autocompletion, closeBrackets, closeCompletion, closeBracketsKeymap, completionKeymap, type Completion, type CompletionSource } from "@codemirror/autocomplete";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { PostgreSQL, sql, type SQLNamespace } from "@codemirror/lang-sql";
import { bracketMatching, HighlightStyle, indentOnInput, indentUnit, syntaxHighlighting, syntaxTree } from "@codemirror/language";
import { highlightSelectionMatches, searchKeymap } from "@codemirror/search";
import { Compartment, EditorState, StateEffect, StateField, type Extension } from "@codemirror/state";
import {
  Decoration, drawSelection, EditorView, highlightActiveLine, highlightActiveLineGutter, keymap, lineNumbers,
  type DecorationSet,
} from "@codemirror/view";
import { tags } from "@lezer/highlight";
import type { Preferences } from "./options";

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
  { tag: tags.standard(tags.name), color: "var(--syntax-function)" },
  { tag: [tags.operator, tags.punctuation, tags.bracket], color: "var(--syntax-operator)" },
]);

const theme = EditorView.theme({
  "&": { height: "100%", fontSize: "var(--editor-size, 13px)" },
  "&.cm-focused": { outline: "none" },
  ".cm-scroller": { fontFamily: "var(--editor-font, var(--mono))", lineHeight: "1.7" },
  ".cm-content": { padding: "10px 0", caretColor: "var(--text)" },
  ".cm-line": { padding: "0 12px 0 6px" },
  ".cm-cursor": { borderLeftColor: "var(--accent)", borderLeftWidth: "2px" },
  ".cm-gutters": { background: "var(--bg)", color: "var(--muted)", border: "none" },
  ".cm-lineNumbers .cm-gutterElement": { minWidth: "38px", padding: "0 8px 0 12px" },
  ".cm-activeLine, .cm-activeLineGutter": { background: "color-mix(in srgb, var(--surface) 70%, transparent)" },
  "&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground": {
    background: "var(--selected)",
  },
  ".cm-selectionMatch, &.cm-focused .cm-matchingBracket": { background: "var(--raised)" },
  ".cm-sql-error": { textDecoration: "underline wavy var(--danger)", textUnderlineOffset: "3px" },
  ".cm-panels": { background: "var(--surface)", color: "var(--text)", border: "none" },
  ".cm-panels-bottom": { borderTop: "1px solid var(--border)" },
  ".cm-tooltip": { overflow: "hidden", background: "var(--popover)", color: "var(--text)", border: "1px solid var(--border)", borderRadius: "8px", boxShadow: "var(--shadow)" },
  ".cm-tooltip.cm-tooltip-autocomplete > ul": { maxHeight: "260px", minWidth: "260px", maxWidth: "min(560px, 90vw)", padding: "4px", fontFamily: "var(--mono)", fontSize: "12px" },
  ".cm-tooltip.cm-tooltip-autocomplete > ul > li": { display: "flex", alignItems: "center", gap: "8px", padding: "3px 8px", borderRadius: "5px" },
  ".cm-tooltip.cm-tooltip-autocomplete > ul > li[aria-selected]": { background: "var(--selected)", color: "var(--on-selected)" },
  ".cm-completionLabel": { flex: "none" },
  ".cm-completionMatchedText": { textDecoration: "none", fontWeight: "700" },
  ".cm-completionDetail": { flex: "1", marginLeft: "0", overflow: "hidden", color: "var(--muted)", fontStyle: "normal", textAlign: "right", textOverflow: "ellipsis" },
  "li[aria-selected] .cm-completionDetail": { color: "inherit" },
  // The kind of each entry, as a letter in a small box.
  ".cm-completionIcon": { flex: "none", width: "16px", padding: "0", borderRadius: "4px", background: "var(--raised)", color: "var(--muted)", fontSize: "10px", fontWeight: "600", lineHeight: "16px", textAlign: "center", opacity: "1" },
  ".cm-completionIcon-keyword::after": { content: "'K'" },
  ".cm-completionIcon-type::after": { content: "'S'" },
  ".cm-completionIcon-table::after": { content: "'T'" },
  ".cm-completionIcon-view::after": { content: "'V'" },
  ".cm-completionIcon-column::after": { content: "'C'" },
  ".cm-completionIcon-constant::after": { content: "'A'" },
  ".cm-completionIcon-function": { background: "var(--clay-soft)", color: "var(--on-clay-soft)" },
  ".cm-completionIcon-function::after": { content: "'ƒ'" },
  ".cm-completionIcon-table, .cm-completionIcon-view": { background: "var(--selected)", color: "var(--on-selected)" },
  ".cm-textfield": { background: "var(--bg)", border: "1px solid var(--field)" },
  ".cm-button": { background: "transparent", border: "1px solid var(--field)" },
});

export const language = new Compartment();
const choices = new Compartment();

/** The editor's part of the settings. */
export type Choices = Pick<Preferences, "tabSize" | "wrap" | "autocomplete">;

const chosen = ({ tabSize, wrap, autocomplete }: Choices): Extension => [
  EditorState.tabSize.of(tabSize),
  indentUnit.of(" ".repeat(tabSize)),
  wrap ? EditorView.lineWrapping : [],
  // Ctrl+Space works either way. This decides whether typing opens the list.
  autocompletion({ activateOnTyping: autocomplete }),
];

export const useChoices = (from: Choices) => choices.reconfigure(chosen(from));

/** Completion for a database. */
export interface Source {
  tables: SQLNamespace;
  /** The schema that names without one refer to. */
  defaultSchema: string;
  upperCase: boolean;
  /** Finds the columns of the tables that a text mentions. */
  columns: (text: string) => Completion[];
  functions: Completion[];
}

export function sqlWith({ tables, defaultSchema, upperCase, columns, functions }: Source): Extension {
  const mentioned: CompletionSource = (context) => {
    const word = context.matchBefore(/[\p{L}\p{N}_$]+/u);
    if (!word || context.state.sliceDoc(word.from - 1, word.from) === ".") return null;
    if (/^(line|block)comment$|string/i.test(syntaxTree(context.state).resolveInner(context.pos, -1).name)) return null;
    const options = [...columns(context.state.doc.toString()), ...functions];
    return { from: word.from, options, validFor: /^[\p{L}\p{N}_$]*$/u };
  };
  return [
    sql({ dialect: PostgreSQL, schema: tables, defaultSchema, upperCaseKeywords: upperCase }),
    PostgreSQL.language.data.of({ autocomplete: mentioned }),
  ];
}

export function editorState(
  doc: string,
  actions: {
    run: () => void; runAll: () => void; cancel: () => boolean; changed: (text: string) => void;
    moved: (line: number, column: number, selected: number) => void;
  },
  preferences: Choices,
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
      choices.of(chosen(preferences)),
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
        if (!update.docChanged && !update.selectionSet) return;
        const { head, from, to } = update.state.selection.main;
        const line = update.state.doc.lineAt(head);
        actions.moved(line.number, head - line.from + 1, to - from);
      }),
    ],
  });
}
