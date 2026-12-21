import type { Cell } from "../api";

const NUMERIC = new Set(["int2", "int4", "int8", "numeric", "float4", "float8", "oid", "money"]);

export const isNumeric = (typeName: string) => NUMERIC.has(typeName);

export const cellText = (cell: Cell): string =>
  cell === null ? "" : typeof cell === "string" ? cell : cell.short;

/** Tab-separated text, as spreadsheets read it. */
export function toTsv(rows: Cell[][]): string {
  const quote = (text: string) => (/[\t\n\r"]/.test(text) ? `"${text.replaceAll('"', '""')}"` : text);
  return rows.map((row) => row.map((cell) => quote(cellText(cell))).join("\t")).join("\n");
}

export async function copyText(text: string) {
  // The clipboard interface exists only on localhost and over HTTPS.
  if (navigator.clipboard) return navigator.clipboard.writeText(text);
  const focused = document.activeElement as HTMLElement | null;
  const area = document.createElement("textarea");
  area.value = text;
  document.body.append(area);
  area.select();
  document.execCommand("copy");
  area.remove();
  focused?.focus();
}
