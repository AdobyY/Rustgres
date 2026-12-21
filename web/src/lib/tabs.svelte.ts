import {
  api, ApiFail, errorText, readEvents, request,
  type Cell, type Column, type End, type PgFail, type Tx,
} from "./api";
import { app, ask, report } from "./app.svelte";

const SAVE_DELAY = 500;
const PING_INTERVAL = 60_000;
/** How often arriving rows are drawn. */
const DRAW_INTERVAL = 50;

/** One statement's rows. */
export class Result {
  readonly key = crypto.randomUUID();
  columns = $state.raw<Column[]>([]);
  /** The first rows. Later pages are loaded by the grid. */
  rows = $state.raw<Cell[][]>([]);
  resultId = $state<number>();
  end = $state<End>();
  /** All rows, once Postgres has reported the end. */
  total = $state<number>();
  ms = $state(0);
  expired = $state(false);

  constructor(
    readonly sql: string,
    /** Where the statement is in the editor, for running it again. */
    readonly tabId: string,
  ) {}
}

export interface Message {
  kind: "info" | "notice" | "error";
  text: string;
  error?: PgFail;
}

export type Pane = "result" | "messages" | "plan";

export class Tab {
  readonly id: string;
  connectionId: string;
  title = $state("");
  sql = $state.raw("");
  /** Changes when the text was replaced from outside the editor. */
  replaced = $state(0);
  revision: number;
  tx = $state<Tx>("auto");
  running = $state(false);
  results = $state<Result[]>([]);
  shown = $state<Result>();
  pane = $state<Pane>("result");
  messages = $state<Message[]>([]);
  failure = $state<Message | null>(null);
  /** UTF-16 offset of the error in the editor. */
  errorAt = $state<number | null>(null);
  ms = $state<number>();

  private timer: ReturnType<typeof setTimeout> | undefined;
  private saving: Promise<void> | null = null;
  private dirty = false;

  constructor(saved: { id: string; connectionId: string; title: string; sql: string; revision: number; tx?: Tx }) {
    this.id = saved.id;
    this.connectionId = saved.connectionId;
    this.title = saved.title;
    this.sql = saved.sql;
    this.revision = saved.revision;
    this.tx = saved.tx ?? "auto";
  }

  edit(sql: string) {
    this.sql = sql;
    this.errorAt = null;
    this.dirty = true;
    clearTimeout(this.timer);
    this.timer = setTimeout(() => report(this.save()), SAVE_DELAY);
  }

  /** Saves unsaved text, after any save already on its way. */
  async save(leaving = false): Promise<void> {
    clearTimeout(this.timer);
    if (this.saving && !leaving) await this.saving.catch(() => {});
    if (!this.dirty) return;
    this.dirty = false;
    const work = this.send(leaving);
    this.saving = work.finally(() => (this.saving = null));
    try {
      await this.saving;
    } catch (e) {
      this.dirty = true;
      throw e;
    }
  }

  private async send(keepalive: boolean) {
    const { connectionId, title, sql, revision } = this;
    const position = tabs.list.indexOf(this);
    try {
      const body = { connectionId, title, sql, position, revision };
      // Browsers limit what may be sent while a page closes.
      const options = { keepalive: keepalive && sql.length < 20_000 };
      const reply = await request("PUT", `/tabs/${this.id}`, body, options);
      this.revision = (await reply.json()).revision;
    } catch (e) {
      if (!(e instanceof ApiFail && e.status === 409)) throw e;
      const { current } = e.body as { current: { sql: string; revision: number } };
      const mine = this.sql;
      this.revision = current.revision;
      this.sql = current.sql;
      this.replaced++;
      this.dirty = false;
      if (mine === current.sql) return;
      tabs.add(new Tab({ id: crypto.randomUUID(), connectionId, title: `${title} (copy)`, sql: mine, revision: 0 }));
      app.notice = `${title} was changed in another window. Your version is in ${title} (copy).`;
    }
  }

  /** Runs `script`. `base` is where it starts in the editor, or null when it did not come from there. */
  async run(script: string, base: number | null = null) {
    if (this.running || !script.trim()) return;
    const hadTransaction = this.tx !== "auto";
    this.running = true;
    this.results = [];
    this.shown = undefined;
    this.messages = [];
    this.failure = null;
    this.errorAt = null;
    this.ms = undefined;
    let sql = "";
    let result: Result | undefined;
    let rows: Cell[][] = [];
    let drawn = 0;
    let elapsed = 0;
    const fail = (error: PgFail) => {
      let text = error.message;
      if (error.kind === "connection" && hadTransaction) text += " The open transaction was lost.";
      this.failure = { kind: "error", text, error };
      this.messages.push(this.failure);
      if (error.position !== null && base !== null) this.errorAt = base + error.position;
      if (error.kind === "connection") this.tx = "auto";
      this.pane = "messages";
    };
    try {
      const reply = await request("POST", `/tabs/${this.id}/run`, {
        connectionId: this.connectionId,
        script,
      });
      for await (const event of readEvents(reply)) {
        if (Array.isArray(event)) {
          rows.push(event);
          if (result && performance.now() - drawn > DRAW_INTERVAL) {
            result.rows = rows.slice();
            drawn = performance.now();
          }
          continue;
        }
        switch (event.type) {
          case "statement":
            sql = event.sql;
            result = undefined;
            rows = [];
            break;
          case "columns":
            this.results.push(new Result(sql, this.id));
            result = this.results.at(-1)!;
            result.columns = event.columns;
            result.resultId = event.resultId;
            this.shown = result;
            this.pane = "result";
            drawn = 0;
            break;
          case "done": {
            elapsed += event.ms;
            if (result) {
              result.rows = rows;
              result.end = event.end;
              result.ms = event.ms;
              if (event.end === "all") result.total = event.rows;
            }
            this.messages.push({ kind: "info", text: summary(sql, event.rows, event.ms, event.end) });
            break;
          }
          case "notice":
            this.messages.push({ kind: "notice", text: `${event.severity}: ${event.message}` });
            break;
          case "failed":
            if (result) result.rows = rows;
            fail(event.error);
            break;
          case "tx":
            this.tx = event.state;
        }
      }
      if (!this.failure) this.ms = elapsed;
      if (!this.results.length) this.pane = "messages";
    } catch (e) {
      const unknown: PgFail = {
        kind: "rejected", message: errorText(e), detail: null, hint: null, sqlstate: null, position: null,
      };
      fail((e instanceof ApiFail && e.pg) || unknown);
    } finally {
      this.running = false;
    }
  }

  async cancel() {
    // A request that arrives before the statement starts has no effect, so repeat it.
    while (this.running) {
      await api("POST", `/tabs/${this.id}/cancel`);
      await new Promise((resolve) => setTimeout(resolve, 200));
    }
  }

  async reconnect() {
    await api("POST", `/tabs/${this.id}/connect`, { connectionId: this.connectionId });
    this.failure = null;
    this.messages = [{ kind: "info", text: "Connected." }];
  }
}

function summary(sql: string, rows: number, ms: number, end: End): string {
  const command = sql.replace(/^(\s|--.*\n|\/\*[^]*?\*\/|\()+/, "").match(/^\w+/)?.[0].toUpperCase() ?? "Done";
  const count = `${rows.toLocaleString("en")}${end === "more" || end === "firstPage" ? "+" : ""}`;
  return `${command}: ${count} ${rows === 1 && end === "all" ? "row" : "rows"} · ${ms} ms`;
}

class Tabs {
  list = $state<Tab[]>([]);
  /** The active tab of each connection. */
  private chosen = $state<Record<string, string>>({});
  private closed = $state<Tab[]>([]);

  /** The selected connection's tabs. */
  get visible(): Tab[] {
    return this.list.filter((tab) => tab.connectionId === app.connectionId);
  }

  get active(): Tab | undefined {
    const visible = this.visible;
    return visible.find((tab) => tab.id === this.chosen[app.connectionId ?? ""]) ?? visible[0];
  }

  get canReopen() {
    return this.closed.length > 0;
  }

  async load() {
    const saved = await api<ConstructorParameters<typeof Tab>[0][]>("GET", "/tabs");
    this.list = saved.map((tab) => new Tab(tab));
    try {
      this.chosen = JSON.parse(localStorage.getItem("tabs") ?? "{}");
    } catch {
      // The first tab is shown instead.
    }
  }

  /** Every connection has at least one tab. */
  ensure() {
    if (app.connectionId && !this.visible.length) this.open();
  }

  select(tab: Tab) {
    this.chosen[tab.connectionId] = tab.id;
    localStorage.setItem("tabs", JSON.stringify(this.chosen));
  }

  add(tab: Tab) {
    this.list.push(tab);
    const added = this.list.at(-1)!;
    this.select(added);
    added.edit(added.sql);
    return added;
  }

  open(sql = "", title = this.freeTitle()) {
    return this.add(new Tab({ id: crypto.randomUUID(), connectionId: app.connectionId!, title, sql, revision: 0 }));
  }

  private freeTitle() {
    const used = new Set(this.visible.map((tab) => tab.title));
    let n = 1;
    while (used.has(`query${n}`)) n++;
    return `query${n}`;
  }

  async close(tab: Tab) {
    if (tab.running || tab.tx !== "auto") {
      const sure = await ask({
        title: `Close ${tab.title}?`,
        text: tab.running
          ? "Its query is still running. Closing the tab stops it and rolls back any open transaction."
          : "It has an open transaction. Closing the tab will roll back its changes.",
        confirm: "Close tab",
      });
      if (!sure) return;
    }
    const visible = this.visible;
    const index = visible.indexOf(tab);
    const next = visible[index + 1] ?? visible[index - 1];
    if (this.active === tab && next) this.select(next);
    this.list = this.list.filter((other) => other !== tab);
    if (tab.sql.trim()) this.closed.push(tab);
    this.ensure();
    await api("DELETE", `/tabs/${tab.id}`);
  }

  reopen() {
    const tab = this.closed.pop();
    if (tab) this.add(new Tab({ id: crypto.randomUUID(), connectionId: tab.connectionId, title: tab.title, sql: tab.sql, revision: 0 }));
  }

  saveAll(leaving = false) {
    for (const tab of this.list) report(tab.save(leaving));
  }
}

export const tabs = new Tabs();

/** The statement at `cursor`, or the nearest one before it. */
export async function statementAt(script: string, cursor: number) {
  const ranges = await api<{ start: number; end: number }[]>("POST", "/split", { script });
  return ranges.findLast((range) => range.start <= cursor) ?? ranges[0];
}

setInterval(() => {
  if (!app.loggedIn || !tabs.list.length) return;
  // A missed ping is not worth a message. The next run reports any problem.
  api("POST", "/ping", { tabIds: tabs.list.map((tab) => tab.id) }).catch(() => {});
}, PING_INTERVAL);

addEventListener("pagehide", () => tabs.saveAll(true));
addEventListener("visibilitychange", () => {
  if (document.visibilityState === "hidden") tabs.saveAll();
});
