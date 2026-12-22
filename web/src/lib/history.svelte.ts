import { api } from "./api";
import { app, askWith } from "./app.svelte";

export type Outcome = "ok" | "failed" | "cancelled";

export interface HistoryItem {
  id: number;
  connectionId: string;
  sql: string;
  ms: number | null;
  rows: number | null;
  /** Whether there were more rows than `rows`. */
  rowsPartial: boolean;
  status: Outcome;
  error: string | null;
  /** Seconds since 1970. */
  at: number;
  pinned: boolean;
  /** Whether a password was taken out of the SQL, so that running it would do something else. */
  masked: boolean;
}

export interface HistoryFilter {
  q?: string;
  connectionId?: string | null;
  status?: Outcome | null;
  pinned?: boolean;
  /** Only entries older than this one. */
  before?: number;
  limit?: number;
}

class History {
  /** Changes when the history may have changed, so that open lists load again. */
  version = $state(0);

  changed() {
    this.version++;
  }

  load(filter: HistoryFilter): Promise<HistoryItem[]> {
    const given = Object.entries(filter).filter(([, value]) => value !== null && value !== undefined && value !== false && value !== "");
    return api("GET", `/history?${new URLSearchParams(given.map(([name, value]) => [name, String(value)]))}`);
  }

  async pin(item: HistoryItem) {
    await api("PUT", `/history/${item.id}`, { pinned: !item.pinned });
    this.changed();
  }

  async remove(item: HistoryItem) {
    await api("DELETE", `/history/${item.id}`);
    this.changed();
  }

  /** Asks, then clears the history of one connection, or of all. */
  async clear(connectionId: string | null = app.connectionId) {
    const name = app.connections.find((c) => c.id === connectionId)?.name;
    const { yes, option } = await askWith({
      title: "Clear the history?",
      text: `This deletes the statements kept for ${name ?? "every connection"}, and the statistics made from them. It cannot be undone.`,
      option: "Also delete pinned statements",
      confirm: "Clear history",
    });
    if (!yes) return;
    const query = new URLSearchParams({ ...(connectionId ? { connectionId } : {}), pinned: String(option) });
    await api("DELETE", `/history?${query}`);
    this.changed();
  }
}

export const history = new History();

