# Import, step 2: writing to a table

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Append a CSV, JSON or JSONL file to an existing table over HTTP, completely or not at all.

**Architecture:** An `Import` owns one connection and one open transaction. Each part of the file is read by the `Reader` of step 1 and goes through `COPY` into a temporary table of text. `finish` checks every value against its column's type, runs the one `INSERT … SELECT` that was shown, and commits. `Imports` keeps them by id and undoes idle ones.

**Tech stack:** axum 0.8, tokio-postgres 0.7 (`copy_in`), the `import` module.

**Spec:** [2026-12-23-import-design.md](../specs/2026-12-23-import-design.md)

## Global constraints

- No new dependency. The `sink` feature of `futures-util` may be turned on. `std::io::Cursor<Vec<u8>>` implements `Buf`, so `bytes` is not needed.
- `ConnConfig::connect` is the only way to open a connection. Names go through `edit::quote`, texts through `ddl::literal`. No value of the file ever becomes part of a statement.
- Memory: one part of the file, one unfinished row, and at most 1,000 listed problems for each import.
- Work that began must end when the browser leaves (`to_the_end` in `http/tabs.rs`).
- Every test that reaches a database runs on Postgres 15 and 19 with `both`.
- Replace, upsert, skipping rows and checking the preview against the table are step 3. The screen is step 4.

## Review focus

- A text longer than `varchar(n)` is reported and never cut short: an explicit cast would cut it (2).
- A cancel during a long `INSERT` undoes everything, and the answer says so only when it is true (3).
- A part that is sent twice, or out of order, never adds rows twice (3).
- A tab, line break, backslash or the text `\N` in a value arrives unchanged (1).
- An open connection is not left behind by a failed import, a closed browser or a forgotten one (3).

## Interfaces

```rust
// pg/import.rs
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub schema: String,
    pub table: String,
    pub format: Format,
    pub columns: Vec<Mapped>,
    /// All names that the preview showed. Others are reported, because nobody chose to leave them out.
    pub seen: Vec<String>,
}
/// Which column of the file goes to which column of the table.
#[derive(Debug, Clone, Deserialize)]
pub struct Mapped { pub from: String, pub to: String }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Progress { pub rows: u64 }

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Problem {
    pub row: u64,
    pub line: u64,
    /// Absent when the row as a whole is wrong.
    pub column: Option<String>,
    pub message: String,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Problems {
    /// How many rows are invalid.
    pub rows: u64,
    /// The first 1,000 mistakes, in the order of the file.
    pub first: Vec<Problem>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Unexpected { pub name: String, pub rows: u64 }
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Outcome { pub read: u64, pub inserted: u64, pub unexpected: Vec<Unexpected> }

pub enum ImportFail { Pg(PgFail), Broken(Broken), Invalid(Problems), Refused(String), OutOfOrder { expected: u64 }, Ended }

impl Import {
    pub async fn begin(config: &ConnConfig, request: Request) -> Result<Import, ImportFail>;
    /// What `finish` will run.
    pub fn sql(&self) -> &str;
    pub async fn part(&self, number: u64, part: &[u8]) -> Result<Progress, ImportFail>;
    pub async fn finish(&self) -> Result<Outcome, ImportFail>;
    /// Undoes everything. False when the import was already committed.
    pub async fn cancel(&self) -> bool;
}

// pg/imports.rs, beside registry.rs, with the same `Weak` clean-up task
impl Imports {
    pub fn new(idle: Duration) -> Imports;
    pub fn add(&self, import: Import) -> String;
    pub fn get(&self, id: &str) -> Option<Arc<Import>>;
    pub fn remove(&self, id: &str) -> Option<Arc<Import>>;
}
```

`AppState` gets `imports: Arc<Imports>`, with 10 minutes.

## How it works

- **Types.** `format_type(atttypid, atttypmod)`, read in a transaction of its own with an empty `search_path`, so that names are complete. The import itself keeps the search path of the connection, because triggers may need it.
- **Temporary table.** `rustgres_import (row bigint, line bigint, c1 text, …) ON COMMIT DROP`. SQLSTATE 42501 becomes: "This role may not create temporary tables, which an import needs. Ask for the TEMPORARY privilege on the database."
- **Timeouts.** `SET LOCAL statement_timeout = 0` and `idle_in_transaction_session_timeout = 0`. Rustgres has its own limit.
- **A part** is one `COPY … FROM STDIN` in text format, sent in pieces of about 64 KB. Rows that the reader calls invalid are counted and listed, not sent.
- **Lists.** A JSON list for a column of category `A` becomes an array literal with every element in quotes, and nested lists as nested braces. For `json[]` and `jsonb[]` only the outermost list is taken apart.
- **Checking** on Postgres 16 and later: `pg_input_is_valid(c, type)` and `pg_input_error_info`. When this query itself fails, because a type does not support it, and always on Postgres 15: one temporary function for each column that assigns the value to a variable of the full type and returns the error. PL/pgSQL cannot assign a text to a variable of a composite type, so for those, and for domains over them, the function evaluates `$1::type` instead. Nothing is cut there, because only the fields have a length. A savepoint guards the first way. Both name the row, the line and the column.
- **Inserting:** `INSERT INTO "s"."t" ("a", …) SELECT c1::type, … FROM pg_temp.rustgres_import`. A temporary table is read in the order in which it was written, so generated keys follow the file.
- **State.** A `tokio::sync::Mutex` holds the client, the reader and the next part number. `cancel` sets a flag, then asks Postgres to stop every second until it gets the lock, and closes the connection. Work looks at the flag before each statement, and last before `COMMIT`. Any failure closes the connection too; later calls get `Ended`.

## Task 1: staging and appending

Test file: `server/tests/import_table.rs`.

- [ ] Write the tests, see them fail, implement `begin`, `part`, `finish` without checking, commit.

| Test | What it proves |
|---|---|
| `a_csv_file_is_appended` | three parts split inside a value; rows present, `Outcome` exact, old rows kept, nothing visible to another connection before `finish` |
| `texts_arrive_unchanged` | tab, LF, CR, backslash, `\N`, `\.` alone on a line, quotes, emoji; NULL and empty text differ |
| `every_kind_of_type` | `int4[]`, `text[][]`, `jsonb`, `json`, enum, domain, `bytea`, `int4range`, `numeric(20,5)`, `timestamptz(3)`, `uuid`, `inet`, `bit(3)`, `interval`, composite, a type in another schema; from CSV and from JSON, compared with a plain `INSERT` of the same texts |
| `lists_become_arrays` | `[1,null]`, `["a\"b","c\\d","NULL",""]`, `[[1,2],[3,4]]`, `[{"a":1},[2]]` for `jsonb[]` |
| `columns_that_are_left_out_get_their_default` | a serial key follows the order of the file |
| `unexpected_names_are_reported` | a later JSON row with a new name; its count; a name in `seen` is not reported |
| `the_shown_sql_is_exact` | `sql()` for a table with quotes and capitals in its names |
| `what_cannot_be_a_target_is_refused` | view, foreign table (skip when no wrapper), generated column, `GENERATED ALWAYS`, unknown column, one target twice, no columns, unknown table, read-only connection |
| `a_missing_file_column_is_an_error` | the file no longer has a mapped name |

## Task 2: checking values

- [ ] Write the tests, see them fail, implement, commit.

| Test | What it proves |
|---|---|
| `invalid_values_are_listed_and_nothing_is_written` | several rows and columns; exact rows, lines, column names; messages of Postgres; the table unchanged |
| `long_texts_are_not_cut` | `varchar(3)`, `char(3)`, a domain over `varchar(3)`, `bit(3)` with a value that is too long |
| `rows_of_the_wrong_length_are_listed_too` | mixed with invalid values, in the order of the file |
| `a_long_list_ends_after_a_thousand` | 1,500 invalid rows: `rows` 1,500, `first` 1,000 |
| `types_that_raise_errors_are_checked_the_slow_way` | a domain whose check calls a function that raises, on Postgres 19 |
| `a_constraint_undoes_everything` | unique, foreign key, NOT NULL, deferred; the message and detail of Postgres |

## Task 3: over HTTP

- [ ] Write the tests in `server/tests/import_api.rs`, see them fail, implement `http/imports.rs` and `pg/imports.rs`, commit.

| Route | Body | Answer |
|---|---|---|
| `POST /connections/{id}/imports/preview` | `{ format, text, last }` | `{ columns: [{ name, kind }], rows: [{ row, line, values, error }], broken, delimiter }`, at most 100 rows. `values` holds texts and null. `delimiter` is the guess for CSV |
| `POST /connections/{id}/imports` | `Request` | `{ id, sql }` |
| `PUT /imports/{import}/chunks/{n}` | bytes | `Progress` |
| `POST /imports/{import}/finish` | none | `Outcome`; for invalid rows 422 `invalid_rows` with `problems` |
| `DELETE /imports/{import}` | none | 204; 409 `already_imported` when it was committed |

| Test | What it proves |
|---|---|
| `a_file_is_imported_over_http` | preview, begin, parts, finish |
| `parts_must_come_in_order` | the same number again, and a gap: 409, nothing twice |
| `cancelling_undoes_everything` | during `finish` with a slow trigger; the connection is gone from `pg_stat_activity` |
| `an_idle_import_is_undone` | a short limit; the connection is gone; the next call says that it ended |
| `an_import_finishes_when_the_browser_leaves` | with `hang_up` of `tests/api.rs`, during `finish` |
| `a_failed_import_leaves_no_connection` | after `broken` and after invalid rows |
| `a_role_without_temporary_tables_is_told` | the message |
| `imports_need_a_login` | 401 on all five |

- [ ] Add "Memory while importing 1,000,000 rows", at most 60 MB, to `scripts/budgets.mjs`, and to the table in the README.
- [ ] Measure 1 GB once by hand, and write time and memory into the pull request.
- [ ] Update `docs/ARCHITECTURE.md` (imports have their own connection) and row 1.1 of the roadmap.
