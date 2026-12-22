# Rustgres redesign: a calmer place for PostgreSQL

Date: 2026-12-22
Status: approved 2026-12-22

This document changes the [v1 design](2026-12-21-rustgres-design.md). Where the
two disagree, this one wins. Everything it does not mention stays as it was.
Items marked **(call)** were proposed by the implementer and approved with the
plan.

## Intent

Rustgres v1 is fast and light, but it looks like a dense dark developer tool and
lacks everyday comforts. The redesign keeps the engine and makes the product
calm: warm paper-like surfaces, quiet colours, generous spacing, and the features
people expect from a database tool they use all day.

The tagline is "A calmer place for PostgreSQL."

## Decided by the owner

- The visual direction: cosy, inspired by macOS, light first with a warm
  charcoal dark theme. The palette and type are in
  [DESIGN.md](../../brand/DESIGN.md).
- The feature list below.
- The logo drawings in `docs/brand/`, improved rather than replaced.
- Inter and JetBrains Mono, bundled with the application.

## What changes from v1

| v1 | Now |
|---|---|
| ER diagrams are a non-goal | They are a feature |
| No toolbar rows | One toolbar above the editor |
| System fonts, because of the page-load budget | Two bundled fonts. The first-load limit rises from 250 KB to 300 KB **(call)** |
| Dark first | Light by default. A saved theme is kept **(call)** |
| The last 1,000 statements per connection are kept | The same, and pinned ones are kept as well **(call)** |

The other limits do not change. The formatter, the ER diagram, the settings and
the statistics are loaded only when they are opened.

## Non-goals

Those of v1 except ER diagrams. Also: a graphical plan tree, editing the schema
through forms, sharing saved queries between people, and saving results.

## Behaviour

### History

- Every statement that runs is recorded with its connection, time, duration, row
  count, and whether it succeeded, failed or was cancelled.
- Secrets are masked before anything is written **(call)**: the text after
  `PASSWORD`, and passwords inside connection strings. SQL is never written to the
  server's log.
- It can be searched, and filtered by connection and by outcome. An entry can be
  opened in a new tab, run again, copied, pinned or deleted.
- Clearing asks first and says what will be deleted. Pinned entries stay unless
  the user includes them.
- Statistics are computed from the stored history and say so.

### Runs

- The browser sends the options of each run: row limit, page size, timeout,
  auto-commit and whether a lost connection may be reopened. The server stores
  none of them.
- A row limit applies to queries that return rows, not to statements that change
  data. By default there is none, because reading large results in pages is what
  Rustgres is good at **(call)**. When a limit cuts a result short, the status
  says so.
- With auto-commit off, the first statement opens a transaction, except those
  that Postgres refuses inside one. This is what `psql` does.
- A cancelled statement is reported as cancelled, not as failed. A timeout is a
  failure and names the limit.

### Risky statements

`DROP`, `TRUNCATE`, and `UPDATE` or `DELETE` without `WHERE` ask first and show
the SQL. A setting turns this off. Dropping an object from a menu always asks.

### Sorting and filtering a query result

The server runs the query again as a subquery **(call)**. Columns are named by
position, so two columns with the same name work. Values are written as literals,
never as SQL. This is refused, with the reason, when the statement is not a plain
query, or calls a function that may change data.

### Settings

Settings apply at once and survive a restart. A setting exists only if a test
proves that it does something.

### Saved queries

A saved query has a name, SQL, an optional folder, an optional connection, and
can be a favourite. Deleting a connection keeps its saved queries.

### ER diagram

It shows the tables of one schema with their columns, primary keys and foreign
keys, read from the catalogue. Lines show whether each side is one or many, and
whether it is optional. More than 60 tables ask for a choice first **(call)**.
Positions are remembered.

### Data from v1

The first start upgrades the database file in one transaction. An older version
then refuses to open it, so the README tells people to make a copy first.

## Security

- Generated SQL quotes every name and writes every value as a literal. Operators
  and directions come from fixed lists.
- Connections keep their passwords on the server. The browser only learns that
  there is one.
- The content policy still allows nothing from another site. It gains only
  fonts and a web manifest from the server itself.
