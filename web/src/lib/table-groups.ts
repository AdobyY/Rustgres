/** Display-only folders for table names. The database object is never renamed. */
export type TableGrouping = "none" | "first" | "all";

export type TableGroupNode<T> =
  | { kind: "table"; label: string; table: T }
  | { kind: "prefix"; label: string; path: string[]; count: number; children: TableGroupNode<T>[] };

/** A name with an empty segment stays intact from that segment on. */
function prefixParts(name: string, separator: string, mode: TableGrouping) {
  const groups: string[] = [];
  let label = name;
  if (mode === "none" || !separator) return { groups, label };
  while (true) {
    const index = label.indexOf(separator);
    if (index <= 0 || index + separator.length === label.length) break;
    groups.push(label.slice(0, index));
    label = label.slice(index + separator.length);
    if (mode === "first") break;
  }
  return { groups, label };
}

/** Group within one schema and one kind. Preserve the order of the input tables. */
export function groupTables<T extends { name: string }>(tables: T[], separator: string, mode: TableGrouping): TableGroupNode<T>[] {
  type Branch = { folders: Map<string, { node: Extract<TableGroupNode<T>, { kind: "prefix" }>; branch: Branch }>; tables: TableGroupNode<T>[] };
  const branch = (): Branch => ({ folders: new Map(), tables: [] });
  const root = branch();
  for (const table of tables) {
    const { groups, label } = prefixParts(table.name, separator, mode);
    let current = root;
    const path: string[] = [];
    for (const part of groups) {
      path.push(part);
      let folder = current.folders.get(part);
      if (!folder) {
        folder = { node: { kind: "prefix", label: part, path: [...path], count: 0, children: [] }, branch: branch() };
        current.folders.set(part, folder);
      }
      folder.node.count++;
      current = folder.branch;
    }
    current.tables.push({ kind: "table", label, table });
  }
  const finish = (current: Branch): TableGroupNode<T>[] => [
    ...Array.from(current.folders.values(), ({ node, branch }) => ({ ...node, children: finish(branch) })),
    ...current.tables,
  ];
  return finish(root);
}
