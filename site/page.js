const $ = (id) => document.getElementById(id);

// The example builds the same statements as server/src/pg/edit.rs.
const ROWS = [
  { id: "1", name: "Sage notebook", price: "12.90" },
  { id: "2", name: "Linen desk lamp", price: "64.50" },
  { id: "3", name: "Clay planter", price: "39.90" },
  { id: "4", name: "Oat grinder", price: "51.25" },
];
const literal = (text) => {
  const doubled = text.replaceAll("'", "''");
  return doubled.includes("\\") ? `E'${doubled.replaceAll("\\", "\\\\")}'` : `'${doubled}'`;
};
const where = (row) => `WHERE "id" = ${literal(row.id)} AND xmin = '671';`;

const rows = ROWS.map((row) => {
  const tr = $("rows").insertRow();
  tr.insertCell().textContent = row.id;
  tr.insertCell().textContent = row.name;
  const input = document.createElement("input");
  Object.assign(input, { value: row.price, inputMode: "decimal", autocomplete: "off" });
  input.setAttribute("aria-label", `Price of ${row.name}`);
  tr.insertCell().append(input);
  const remove = document.createElement("button");
  remove.type = "button";
  tr.insertCell().append(remove);
  const item = { row, tr, input, remove, removed: false };
  input.addEventListener("input", show);
  remove.addEventListener("click", () => {
    item.removed = !item.removed;
    show();
  });
  return item;
});

function show() {
  const removed = rows.filter((r) => r.removed);
  const changed = rows.filter((r) => !r.removed && r.input.value !== r.row.price);
  for (const r of rows) {
    r.tr.className = r.removed ? "removed" : changed.includes(r) ? "changed" : "";
    r.input.disabled = r.removed;
    r.remove.textContent = r.removed ? "Keep" : "Delete";
    r.remove.setAttribute("aria-label", `${r.remove.textContent} ${r.row.name}`);
  }
  const count = removed.length + changed.length;
  $("summary").textContent = count ? `Review ${count} ${count === 1 ? "change" : "changes"}` : "No changes yet";
  $("sql").textContent = [
    ...removed.map((r) => `DELETE FROM "public"."products" ${where(r.row)}`),
    ...changed.map((r) => `UPDATE "public"."products" SET "price" = ${literal(r.input.value)} ${where(r.row)}`),
  ].join("\n\n");
  $("reset").disabled = !count;
}

$("reset").addEventListener("click", () => {
  for (const r of rows) {
    r.removed = false;
    r.input.value = r.row.price;
  }
  show();
  rows[0].input.focus();
});
// Start with one change, so that the example explains itself.
rows[2].input.value = "34.90";
show();

const SHOTS = {
  diagram: "Seven tables of a shop, joined by lines that show their foreign keys",
  history: "A list of statements that ran, each with its result, time, duration and row count",
  statistics: "A table of queries with their fastest, average and slowest run, and the last runs of one of them",
  menu: "The menu of a table, with View data, Edit data, Generate SELECT and Drop table",
  settings: "The settings of the editor: font size, font, tab size, wrapping, suggestions and keywords",
};
for (const button of document.querySelectorAll("[data-shot]")) {
  button.addEventListener("click", () => {
    const name = button.dataset.shot;
    for (const other of document.querySelectorAll("[data-shot]")) other.setAttribute("aria-pressed", other === button);
    $("shot-dark").srcset = `images/${name}-dark.png`;
    $("shot").src = `images/${name}-light.png`;
    $("shot").alt = SHOTS[name];
  });
}

$("play").addEventListener("click", () => {
  const film = $("film");
  film.alt = "A recording: a query over a million rows, a jump to the last one, then a price edited from the keyboard";
  film.src = "images/demo.gif";
  $("play").remove();
});

$("copy").addEventListener("click", async () => {
  try {
    await navigator.clipboard.writeText($("command").textContent);
    $("copy").textContent = "Copied";
  } catch {
    getSelection().selectAllChildren($("command"));
    $("copy").textContent = "Selected, now copy it";
  }
  setTimeout(() => ($("copy").textContent = "Copy"), 2500);
});
