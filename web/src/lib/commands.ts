import { api } from "./api";
import { app, ask, currentConnection, logOut, nextTheme, refreshConnections, report, selectConnection } from "./app.svelte";
import { catalog } from "./catalog.svelte";
import { toggleTree } from "./layout.svelte";
import { currentStatement, run, runAll } from "./run";
import { tabs } from "./tabs.svelte";

export interface Command {
  id: string;
  title: string;
  /** Such as `Ctrl+Shift+Enter`. `Ctrl` stands for Command on a Mac. */
  shortcut?: string;
  /** Who acts on the shortcut. The default is the page, wherever the focus is. */
  within?: "editor" | "grid";
  enabled: () => boolean;
  run: () => void;
}

const always = () => true;
const query = () => (tabs.active?.object ? undefined : tabs.active);
const table = () => (tabs.active?.table?.view === "data" ? tabs.active.table : undefined);
const grid = () => (tabs.active?.pane === "result" ? tabs.active.shown?.grid : undefined);
const editing = () => (table()?.editable ? grid() : undefined);
const idle = () => !!query() && !tabs.active!.running;

function explain(analyze: boolean) {
  const tab = query();
  if (!tab) return;
  report(
    currentStatement(tab).then((statement) => {
      if (statement) return tab.explain(statement.sql, statement.base, analyze);
    }),
  );
}

async function clearHistory() {
  const connection = currentConnection();
  if (!connection) return;
  const sure = await ask({
    title: "Clear the history?",
    text: `This deletes every statement kept for ${connection.name}. It cannot be undone.`,
    confirm: "Clear history",
  });
  if (sure) await api("DELETE", `/history?${new URLSearchParams({ connectionId: connection.id })}`);
}

async function deleteConnection() {
  const connection = currentConnection();
  if (!connection) return;
  const sure = await ask({
    title: `Delete ${connection.name}?`,
    text: "This deletes the saved connection with its query tabs and history. The database itself is not touched.",
    confirm: "Delete connection",
  });
  if (!sure) return;
  await api("DELETE", `/connections/${connection.id}`);
  tabs.forget(connection.id);
  await refreshConnections();
}

async function leave() {
  if (await tabs.leave()) await logOut();
}

const COMMANDS: Command[] = [
  { id: "run", title: "Run statement or selection", shortcut: "Ctrl+Enter", within: "editor", enabled: idle, run: () => run(query()!) },
  { id: "run-all", title: "Run everything", shortcut: "Ctrl+Shift+Enter", within: "editor", enabled: idle, run: () => runAll(query()!) },
  {
    id: "cancel", title: "Cancel", shortcut: "Esc", within: "editor",
    enabled: () => !!(tabs.active?.running || tabs.active?.exporting || tabs.active?.loading), run: () => report(tabs.active!.cancel()),
  },
  { id: "new-tab", title: "New tab", shortcut: "Alt+N", enabled: () => !!app.connectionId, run: () => tabs.open() },
  { id: "close-tab", title: "Close tab", shortcut: "Alt+W", enabled: () => !!tabs.active, run: () => report(tabs.close(tabs.active!)) },
  { id: "reopen-tab", title: "Reopen closed tab", enabled: () => tabs.canReopen, run: () => tabs.reopen() },
  { id: "open-table", title: "Open table…", shortcut: "Ctrl+P", enabled: () => !!app.connectionId, run: () => (app.palette = "tables") },
  { id: "history", title: "History…", shortcut: "Alt+H", enabled: () => !!app.connectionId, run: () => (app.palette = "history") },
  { id: "explain", title: "Explain", shortcut: "Alt+E", enabled: idle, run: () => explain(false) },
  { id: "analyze", title: "Explain analyze", shortcut: "Alt+Shift+E", enabled: idle, run: () => explain(true) },
  { id: "commit", title: "Commit", enabled: () => tabs.active?.tx === "open" && !tabs.active.running, run: () => report(tabs.active!.run("commit")) },
  { id: "rollback", title: "Roll back", enabled: () => !!tabs.active && tabs.active.tx !== "auto" && !tabs.active.running, run: () => report(tabs.active!.run("rollback")) },
  { id: "export-csv", title: "Export CSV", enabled: () => !!grid() && !tabs.active!.running, run: () => report(tabs.active!.export("csv")) },
  { id: "export-json", title: "Export JSON", enabled: () => !!grid() && !tabs.active!.running, run: () => report(tabs.active!.export("json")) },
  { id: "copy", title: "Copy selected cells", shortcut: "Ctrl+C", within: "grid", enabled: () => !!grid(), run: () => grid()!.copy() },
  { id: "view", title: "View value", shortcut: "Space", within: "grid", enabled: () => !!grid(), run: () => grid()!.view() },
  { id: "end", title: "Go to last row", shortcut: "Ctrl+End", within: "grid", enabled: () => !!grid(), run: () => report(grid()!.goToEnd()) },
  { id: "add-row", title: "Add row", enabled: () => !!editing(), run: () => editing()!.addRow() },
  { id: "delete-row", title: "Delete row", shortcut: "Ctrl+Delete", within: "grid", enabled: () => !!editing(), run: () => editing()!.deleteRows() },
  { id: "set-null", title: "Set NULL", shortcut: "Ctrl+Backspace", within: "grid", enabled: () => !!editing(), run: () => editing()!.setNull() },
  { id: "undo", title: "Undo change", shortcut: "Ctrl+Z", within: "grid", enabled: () => !!editing() && !!table()!.count, run: () => editing()!.undo() },
  { id: "review", title: "Review changes", enabled: () => !!editing() && !!table()!.count, run: () => report(table()!.preview()) },
  { id: "sort-up", title: "Sort column ascending", shortcut: "Alt+Up", within: "grid", enabled: () => !!table() && !!grid(), run: () => grid()!.sort(false) },
  { id: "sort-down", title: "Sort column descending", shortcut: "Alt+Down", within: "grid", enabled: () => !!table() && !!grid(), run: () => grid()!.sort(true) },
  { id: "reload", title: "Reload rows", enabled: () => !!table(), run: () => report(table()!.reload()) },
  { id: "refresh", title: "Refresh schema", enabled: () => !!app.connectionId, run: () => void catalog.refresh() },
  { id: "tree", title: "Show or hide schema tree", shortcut: "Alt+B", enabled: () => !app.form, run: toggleTree },
  { id: "clear-history", title: "Clear history", enabled: () => !!app.connectionId, run: () => report(clearHistory()) },
  { id: "theme", title: "Change theme", enabled: always, run: nextTheme },
  { id: "add-connection", title: "Add connection", enabled: always, run: () => (app.form = "new") },
  { id: "edit-connection", title: "Edit connection", enabled: () => !!currentConnection() && app.connectionId !== "env", run: () => (app.form = currentConnection()!) },
  { id: "delete-connection", title: "Delete connection", enabled: () => !!currentConnection() && app.connectionId !== "env", run: () => report(deleteConnection()) },
  { id: "palette", title: "Search commands", shortcut: "Ctrl+K", enabled: always, run: () => (app.palette = "commands") },
  { id: "log-out", title: "Log out", enabled: always, run: () => report(leave()) },
];

export function commands(): Command[] {
  const others = app.connections.filter((c) => c.id !== app.connectionId);
  return [
    ...COMMANDS,
    ...others.map((c) => ({
      id: `switch-${c.id}`,
      title: `Switch to ${c.name}`,
      enabled: always,
      run: () => {
        app.form = null;
        selectConnection(c.id);
      },
    })),
  ];
}

const isMac = navigator.platform.startsWith("Mac");
export const shortcutText = (shortcut: string) =>
  isMac ? shortcut.replace("Ctrl", "⌘").replace("Alt", "⌥").replace("Shift", "⇧").replaceAll("+", "") : shortcut;

/** Runs the command for a key that works anywhere on the page. */
export function handleShortcut(event: KeyboardEvent) {
  if (app.question || !app.loggedIn) return;
  const control = event.ctrlKey || event.metaKey;
  if (control === event.altKey) return;
  // With Alt, some layouts and systems type another character, so go by the key itself.
  const key = event.code.startsWith("Key") ? event.code.slice(3) : event.key;
  const pressed = `${control ? "Ctrl" : "Alt"}+${event.shiftKey ? "Shift+" : ""}${key}`;
  const command = COMMANDS.find((c) => !c.within && c.shortcut === pressed);
  if (!command) return;
  event.preventDefault();
  event.stopPropagation();
  if (app.palette) app.palette = null;
  if (command.enabled()) command.run();
}
