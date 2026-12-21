import type { Result } from "./tabs.svelte";

export type Format = "csv" | "json";

/** What an export of rows held by the browser would lack, or `null`. */
export function incomplete(result: Result): string | null {
  const rows = result.held();
  const count = rows.length.toLocaleString("en");
  if (result.end === "firstPage") {
    return `Only the first ${count} rows were loaded, because other statements follow this one. Run it alone to export every row.`;
  }
  if (result.end === "discarded") {
    return `Only the first ${count} rows were kept, because this statement cannot be read in pages.`;
  }
  if (result.expired) return `This result is closed. Only the first ${count} rows are still available. Run it again to export every row.`;
  const short = rows.flat().filter((cell) => cell !== null && typeof cell === "object").length;
  if (short) return `${short.toLocaleString("en")} long values were loaded only in part, and would be cut off in the file.`;
  return null;
}

/** Lets the browser download a file straight from the server. */
export function saveLink(href: string, name = "") {
  const link = document.createElement("a");
  link.href = href;
  link.download = name;
  link.click();
}

export function saveBlob(blob: Blob, name: string) {
  const url = URL.createObjectURL(blob);
  saveLink(url, name);
  setTimeout(() => URL.revokeObjectURL(url), 60_000);
}
