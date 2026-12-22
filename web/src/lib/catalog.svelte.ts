import { type SQLNamespace } from "@codemirror/lang-sql";
import { api, ApiFail, errorText } from "./api";

export interface CatalogObject {
  oid: number;
  schema: string;
  name: string;
  kind: string;
  /** The partitioned table this is a partition of. */
  parent?: number;
  /** What tells functions with the same name apart. */
  arguments?: string;
}

export interface TreeRow {
  key: string;
  depth: number;
  label: string;
  kind: "schema" | "group" | "object" | "message";
  /** `undefined` when there is nothing inside. */
  open?: boolean;
  object?: CatalogObject;
  schema: string;
  /** Muted text after the label. */
  note?: string;
}

const GROUPS: [name: string, kinds: string[]][] = [
  ["Tables", ["table", "foreign table"]],
  ["Views", ["view"]],
  ["Materialized views", ["materialized view"]],
  ["Functions", ["function", "procedure", "aggregate"]],
  ["Sequences", ["sequence"]],
  ["Types", ["type"]],
];

export const objectKey = (object: CatalogObject) => `o:${object.kind}:${object.oid}`;
const schemaKey = (name: string) => `s:${name}`;
const groupKey = (schema: string, group: string) => `g:${group}:${schema}`;

class Catalog {
  /** Changes when the schema may have changed, so that open details load again. */
  version = $state(0);
  system = $state(false);
  filter = $state("");
  loading = $state(false);
  error = $state<string | null>(null);
  private connectionId: string | null = null;
  private schemas = $state.raw<{ name: string; system: boolean }[]>([]);
  private objects = $state.raw<Record<string, CatalogObject[]>>({});
  private open = $state.raw<ReadonlySet<string>>(new Set());
  private found = $state.raw<CatalogObject[] | null>(null);
  /** Tables and columns for completion, by schema. */
  private known = $state.raw<Record<string, Record<string, string[]>>>({});
  private asked = new Set<string>();
  private timer: ReturnType<typeof setTimeout> | undefined;

  /** Starts over for another connection. */
  use(connectionId: string | null) {
    if (connectionId === this.connectionId) return;
    this.connectionId = connectionId;
    this.schemas = [];
    this.objects = {};
    this.found = null;
    this.filter = "";
    this.error = null;
    this.open = new Set([schemaKey("public"), groupKey("public", "Tables")]);
    this.known = {};
    this.asked.clear();
    if (connectionId) void this.refresh();
  }

  private refreshes = 0;

  /** Reads everything shown again. */
  async refresh() {
    const turn = ++this.refreshes;
    this.asked.clear();
    this.complete("public");
    this.version++;
    await this.attempt(async (get) => {
      const schemas = await get<typeof this.schemas>("schemas", { system: this.system });
      // A newer refresh knows more.
      if (turn !== this.refreshes) return () => {};
      const names = schemas.map((s) => s.name).filter((name) => this.open.has(schemaKey(name)));
      const lists = await Promise.all(names.map((schema) => get<CatalogObject[]>("objects", { schema })));
      return () => {
        if (turn !== this.refreshes) return;
        this.schemas = schemas;
        this.objects = Object.fromEntries(names.map((name, i) => [name, lists[i]!]));
      };
    });
    if (this.filter) this.find();
  }

  showSystem(system: boolean) {
    this.system = system;
    void this.refresh();
  }

  search(text: string) {
    this.filter = text;
    clearTimeout(this.timer);
    if (text.trim()) this.timer = setTimeout(() => this.find(), 150);
    else this.found = null;
  }

  private find() {
    const q = this.filter.trim();
    void this.attempt(async (get) => {
      const found = await get<CatalogObject[]>("search", { q, system: this.system });
      return () => {
        if (this.filter.trim() === q) this.found = found;
      };
    });
  }

  toggle(row: TreeRow, open = !row.open) {
    if (row.open === undefined || row.open === open) return;
    const next = new Set(this.open);
    if (open) next.add(row.key);
    else next.delete(row.key);
    if (row.kind === "schema" && open) {
      next.add(groupKey(row.schema, "Tables"));
      if (!this.objects[row.schema]) {
        void this.attempt(async (get) => {
          const objects = await get<CatalogObject[]>("objects", { schema: row.schema });
          return () => (this.objects = { ...this.objects, [row.schema]: objects });
        });
      }
    }
    this.open = next;
  }

  /** Loads something and keeps it, unless the connection changed meanwhile. */
  private async attempt(
    work: (get: <T>(path: string, query: Record<string, unknown>) => Promise<T>) => Promise<() => void>,
  ) {
    const id = this.connectionId;
    this.loading = true;
    try {
      const keep = await work((path, query) => {
        const text = new URLSearchParams(Object.entries(query).map(([k, v]) => [k, String(v)]));
        return api("GET", `/connections/${id}/catalog/${path}?${text}`);
      });
      if (id !== this.connectionId) return;
      keep();
      this.error = null;
    } catch (e) {
      if (id === this.connectionId && !(e instanceof ApiFail && e.code === "login_required")) {
        this.error = errorText(e);
      }
    } finally {
      if (id === this.connectionId) this.loading = false;
    }
  }

  rows: TreeRow[] = $derived.by(() => {
    if (this.found) {
      return this.found.map((object) => ({
        key: objectKey(object),
        depth: 0,
        label: object.name,
        kind: "object" as const,
        object,
        schema: object.schema,
        note: object.schema + (object.arguments ? ` (${object.arguments})` : ""),
      }));
    }
    const rows: TreeRow[] = [];
    for (const { name: schema } of this.schemas) {
      const open = this.open.has(schemaKey(schema));
      rows.push({ key: schemaKey(schema), depth: 0, label: schema, kind: "schema", schema, open });
      if (open) this.addObjects(rows, schema);
    }
    return rows;
  });

  private addObjects(rows: TreeRow[], schema: string) {
    const objects = this.objects[schema];
    if (!objects?.length) {
      const label = objects ? "Empty" : "Loading…";
      rows.push({ key: `m:${schema}`, depth: 1, label, kind: "message", schema });
      return;
    }
    const ids = new Set(objects.map((object) => object.oid));
    const partitions = Map.groupBy(
      objects.filter((object) => object.parent !== undefined && ids.has(object.parent)),
      (object) => object.parent!,
    );
    const add = (object: CatalogObject, depth: number) => {
      const inside = object.kind === "table" ? partitions.get(object.oid) : undefined;
      const key = objectKey(object);
      const open = inside && this.open.has(key);
      const note = object.arguments === undefined ? undefined : `(${object.arguments})`;
      rows.push({ key, depth, label: object.name, kind: "object", object, schema, open, note });
      if (open) for (const partition of inside) add(partition, depth + 1);
    };
    for (const [group, kinds] of GROUPS) {
      const members = objects.filter(
        (object) => kinds.includes(object.kind) && !(object.parent !== undefined && ids.has(object.parent)),
      );
      if (!members.length) continue;
      const key = groupKey(schema, group);
      const open = this.open.has(key);
      const note = members.length.toLocaleString("en");
      rows.push({ key, depth: 1, label: group, kind: "group", schema, open, note });
      if (open) for (const object of members) add(object, 2);
    }
  }

  /** Loads a schema's tables and columns for completion. */
  complete(schema: string) {
    const id = this.connectionId;
    if (!id || this.asked.has(schema)) return;
    this.asked.add(schema);
    const query = new URLSearchParams({ schema });
    api<{ name: string; columns: string[] }[]>("GET", `/connections/${id}/catalog/completion?${query}`).then(
      (tables) => {
        if (id !== this.connectionId) return;
        this.known = { ...this.known, [schema]: Object.fromEntries(tables.map((t) => [t.name, t.columns])) };
      },
      // The tree reports connection problems. Completion only does without.
      () => this.asked.delete(schema),
    );
  }

  /** Loads the schemas that `text` refers to, as in `sales.`. */
  completeFor(text: string) {
    for (const { name } of this.schemas) {
      if (!this.asked.has(name) && text.includes(`${name}.`)) this.complete(name);
    }
  }

  namespace: SQLNamespace = $derived(
    Object.fromEntries(this.schemas.map(({ name }) => [name, this.known[name] ?? {}])),
  );

  /** Columns of the tables that `text` mentions, so they complete without an alias. */
  columnsIn(text: string): { column: string; table: string }[] {
    const words = new Set(text.match(/[\p{L}_][\p{L}\p{N}_$]*/gu));
    return Object.values(this.known).flatMap((tables) =>
      Object.entries(tables)
        .filter(([table]) => words.has(table))
        .flatMap(([table, columns]) => columns.map((column) => ({ column, table }))),
    );
  }
}

export const catalog = new Catalog();
