import { api, ApiFail, errorText, whenLoggedOut, type Connection } from "./api";

export type Theme = "system" | "dark" | "light";
const THEMES: Theme[] = ["system", "dark", "light"];

/** A question that must be answered before something is lost. */
export interface Question {
  title: string;
  text: string;
  confirm: string;
  answer: (yes: boolean) => void;
}

export const app = $state({
  /** `null` until the server has said. */
  loggedIn: null as boolean | null,
  connections: [] as Connection[],
  connectionId: null as string | null,
  /** The connection form: closed, for a new connection, or for an existing one. */
  form: null as null | "new" | Connection,
  theme: readTheme(),
  /** A message about something that needs attention. */
  notice: null as string | null,
  question: null as Question | null,
  palette: null as null | "commands" | "history" | "tables",
});

function readTheme(): Theme {
  const saved = localStorage.getItem("theme") as Theme;
  return THEMES.includes(saved) ? saved : "system";
}

const prefersLight = matchMedia("(prefers-color-scheme: light)");
prefersLight.addEventListener("change", applyTheme);

export function applyTheme() {
  const system = prefersLight.matches ? "light" : "dark";
  document.documentElement.dataset.theme = app.theme === "system" ? system : app.theme;
}

export function nextTheme() {
  app.theme = THEMES[(THEMES.indexOf(app.theme) + 1) % THEMES.length]!;
  // Kept in the browser too, so the page never flashes the other theme while loading.
  localStorage.setItem("theme", app.theme);
  applyTheme();
  report(api("PUT", "/settings/theme", { value: app.theme }));
}

whenLoggedOut(() => (app.loggedIn = false));

/** Work to finish before the workspace is shown. */
export const whenEntering: (() => Promise<void>)[] = [];

/** Shows a background failure, unless it was only the login running out. */
export function report(work: Promise<unknown>) {
  work.catch((e) => {
    if (!(e instanceof ApiFail && e.code === "login_required")) app.notice = errorText(e);
  });
}

export async function start() {
  try {
    await api("GET", "/me");
  } catch (e) {
    if (e instanceof ApiFail && e.code !== "login_required") app.notice = e.message;
    app.loggedIn = false;
    return;
  }
  await enter();
}

export async function enter() {
  const [connections, theme] = await Promise.all([
    api<Connection[]>("GET", "/connections"),
    api<{ value: Theme | null }>("GET", "/settings/theme"),
  ]);
  if (theme.value && THEMES.includes(theme.value)) {
    app.theme = theme.value;
    localStorage.setItem("theme", app.theme);
    applyTheme();
  }
  await Promise.all(whenEntering.map((load) => load()));
  setConnections(connections);
  app.loggedIn = true;
}

function setConnections(connections: Connection[]) {
  app.connections = connections;
  const wanted = app.connectionId ?? localStorage.getItem("connection");
  const found = connections.find((c) => c.id === wanted) ?? connections[0];
  app.connectionId = found?.id ?? null;
  app.form = found ? null : "new";
}

export async function refreshConnections(select?: string) {
  if (select) selectConnection(select);
  setConnections(await api<Connection[]>("GET", "/connections"));
}

export function selectConnection(id: string) {
  app.connectionId = id;
  localStorage.setItem("connection", id);
}

export function currentConnection(): Connection | undefined {
  return app.connections.find((c) => c.id === app.connectionId);
}

export function ask(question: Omit<Question, "answer">): Promise<boolean> {
  return new Promise((resolve) => {
    app.question = {
      ...question,
      answer: (yes) => {
        app.question = null;
        resolve(yes);
      },
    };
  });
}

export async function logOut() {
  await api("POST", "/logout");
  app.loggedIn = false;
}
