import { pickedCompletion, type Completion } from "@codemirror/autocomplete";
import type { SQLNamespace } from "@codemirror/lang-sql";
import type { EditorView } from "@codemirror/view";
import { BUILTINS } from "./builtins";

/** What the server knows about one schema. */
export interface Known {
  tables: { name: string; kind: string; columns: { name: string; typeName: string }[] }[];
  functions: { name: string; arguments: string; returns: string | null }[];
}

/** A name as SQL needs it. */
export const quoted = (name: string) => (/^[a-z_][a-z0-9_$]*$/.test(name) ? name : `"${name.replaceAll('"', '""')}"`);

const column = ({ name, typeName }: { name: string; typeName: string }): Completion => ({
  label: name, apply: quoted(name), type: "column", detail: typeName,
});

/** Schemas with their tables and columns, for names with dots and for aliases. */
export function namespace(known: Record<string, Known>, schemas: string[]): SQLNamespace {
  const tables = (schema: string) =>
    (known[schema]?.tables ?? []).map(({ name, kind, columns }) => {
      const type = kind.includes("view") ? "view" : "table";
      return [name, { self: { label: name, apply: quoted(name), type, detail: kind }, children: columns.map(column) }];
    });
  return Object.fromEntries(schemas.map((schema) => [schema, Object.fromEntries(tables(schema))]));
}

/** Columns of the tables that `text` mentions, so they complete without an alias. */
export function columnsIn(known: Record<string, Known>, text: string): Completion[] {
  const words = new Set(text.match(/[\p{L}_][\p{L}\p{N}_$]*/gu));
  return Object.values(known)
    .flatMap(({ tables }) => tables.filter((table) => words.has(table.name)))
    .flatMap((table) => table.columns.map((c) => ({ ...column(c), detail: `${c.typeName} · ${table.name}`, boost: 1 })));
}

/** Writes the brackets as well, and puts the cursor where the arguments go. */
const call = (name: string, takesNone: boolean) => (view: EditorView, completion: Completion, from: number, to: number) => {
  const open = view.state.sliceDoc(to, to + 1) === "(";
  const text = open ? name : `${name}()`;
  const anchor = from + text.length - (open || takesNone ? 0 : 1);
  view.dispatch({ changes: { from, to, insert: text }, selection: { anchor }, annotations: pickedCompletion.of(completion) });
};

const builtins = BUILTINS.map((line): Completion => {
  const at = line.indexOf("(");
  const name = line.slice(0, at);
  return { label: name, detail: line.slice(at), type: "function", apply: call(name, line[at + 1] === ")"), boost: -1 };
});

/** The functions of Postgres and of the database. Those outside `path` carry their schema. */
export function functionOptions(known: Record<string, Known>, ...path: string[]): Completion[] {
  const own = Object.entries(known).flatMap(([schema, { functions }]) =>
    functions.map(({ name, arguments: takes, returns }): Completion => {
      const near = path.includes(schema);
      const full = near ? quoted(name) : `${quoted(schema)}.${quoted(name)}`;
      return {
        label: near ? name : `${schema}.${name}`,
        detail: `(${takes})${returns ? ` → ${returns}` : ""}`,
        type: "function",
        apply: call(full, !takes),
      };
    }),
  );
  return [...own, ...builtins];
}
