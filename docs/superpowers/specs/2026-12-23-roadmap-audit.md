# Audit before the roadmap

Date: 2026-12-23
Version audited: 0.2.0 (`fb95b11`)

This is what Rustgres does today, what the [roadmap](../../ROADMAP.md) can build
on, and what has to be fixed first. It comes from reading the code. Findings
marked "suspected" were not reproduced.

Findings that concern security are not listed here. They are handled as
[SECURITY.md](../../../SECURITY.md) describes.

## Already there: extend, do not rebuild

| Area | What exists |
|---|---|
| Queries | One Postgres connection per tab, server cursors, 500-row pages, streamed rows, cancel, timeouts, transaction tracking, scripts with several results |
| Grid | Virtual rows and columns, one rectangular selection, copy as TSV, resizing with the mouse, deleting and setting NULL for several rows |
| Editing | Staged edits, SQL written by the server and shown for review, one transaction, exactly one row per statement (primary key and `xmin`) |
| Saved queries | Folders, favourites, search, an optional connection |
| Diagram | Dragging, zoom, fit, saved positions, a table chooser with search, cardinality, at most 60 tables |
| Catalogue | Tables, partitions, views, materialized views, sequences, functions, types, indexes, constraints, triggers, and their DDL |
| Stored data | SQLite with versioned upgrades, encrypted passwords, history with passwords masked |

## Partly there

- **Export** writes CSV and JSON only. It streams from the open cursor.
- **Explain** shows Postgres's text plan only.
- **Undo** works on the cell or row at the cursor. There is no list of steps and
  no redo.
- **Table information** is limited to size and an estimated row count.
  "Statistics" means Rustgres's own query history today, so a new screen about
  the database needs another name.
- **Snippets** are mostly covered by saved queries.

## Missing

Import, SSH tunnels, an activity monitor, graphical plans, schema comparison,
query parameters (`$1` is refused today), charts, pivot tables, comparing
results, pasting, filling and duplicating cells, column order, hiding, pinning
and remembering columns, editors for each type, and saving a diagram as a
picture.

## Defects

| # | Defect | Where | Fixed with |
|---|---|---|---|
| 1 | Applying edits and explaining run inside the request. If the browser disconnects, the work can stop after `BEGIN` while the session still believes that no transaction is open, and later writes can be lost. Reproduced on Postgres 15 and 19 | `http/tabs.rs`, `pg/session.rs` | Stage 0 |
| 2 | Cancelling has no effect when it arrives between two statements of a script, or between two steps of one statement | `pg/session.rs` | Stage 0 |
| 3 | The upgrade to version 2 of the stored data runs for every older version, so adding version 3 would fail on existing data | `store/upgrade.rs` | Stage 0 |
| 4 | Copying several cells copies the old value of a cell that is staged as NULL. A copy can contain blanks when its first rows are pushed out of memory while its last ones load, and one cell is copied as empty text when its row is not in memory | `Grid.svelte`, `grid/pages.ts` | Stage 0 |
| 5 | The README runs the server tests before the web build that one of them needs | `README.md` | Stage 0 |
| 6 | Undo in a new row deletes the row. Deleting an edited row forgets its edits. Ctrl+Shift+Z undoes instead of redoing | `table.svelte.ts`, `Grid.svelte` | Data grid |
| 7 | Sorting, filtering or applying in a table tab resets column widths and the cursor. The grid can announce a cell that is not on the page | `tabs.svelte.ts`, `Grid.svelte` | Data grid |
| 8 | Exporting an expired result can write no rows | `tabs.svelte.ts` | Export formats |
| 9 | The statement timeout does not apply to Explain or to table tabs | `http/tabs.rs` | Visual explain |
| 10 | If one size query fails, for example because the table is locked, all details are missing | `pg/catalog.rs` | Table statistics |
| 11 | If the settings fail to load, shortcuts stop working until the page is reloaded. Alt+W closes a tab behind the connection form | `App.svelte`, `commands.ts` | A fix of its own |

## Constraints

- **The first page load is the tightest limit: 278 of 300 KB.** The image (4.1
  of 20 MB) and memory (7 of 60 MB) have room. New screens load when they are
  opened.
- **A request may be at most 16 MB,** so an import arrives in parts.
- **The image holds nothing but the binary.** There is no `ssh` program to call.
- **The content policy** does not allow web workers or `blob:` pictures. It
  stays as it is.
- **The schema tree, completion and details share one connection.** Anything
  that polls or reads a whole schema needs its own.
