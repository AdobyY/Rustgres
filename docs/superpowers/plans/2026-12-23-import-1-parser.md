# Import, step 1: parsers

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Read rows from the parts of a CSV, JSON or JSONL file, and suggest a type for each column.

**Architecture:** A `Reader` takes bytes in parts of any size and hands over each row that is complete. It hides which format it reads: all give rows of values under one list of unique column names. A `Detector` for each column suggests its type. Nothing here knows about HTTP or Postgres connections.

**Tech stack:** Rust 1.100, `serde`, `serde_json` with its `raw_value` feature.

**Spec:** [2026-12-23-import-design.md](../specs/2026-12-23-import-design.md)

## Global constraints

- No new dependency. Turning on `raw_value` of `serde_json` is allowed; `arbitrary_precision` is not, because it changes every other use.
- Limits: `MAX_COLUMNS = 1600`, `MAX_ROW = 16 * 1024 * 1024` bytes.
- Memory is bounded by the part, plus one unfinished row. Values beyond the number of columns are counted, not kept.
- Comments say why, in plain English. Messages are full sentences without jargon.
- `cargo fmt` and `clippy -D warnings` pass. No `unwrap` or `expect` outside tests.
- No existing file changes, apart from `lib.rs`, `Cargo.toml` and the roadmap.

## Review focus

Each has a test in the task named.

- A part that ends inside a character of several bytes, a CRLF, an escape or a doubled quote gives the same rows (1, 2).
- A forgotten closing quote in a large file ends with the line where it opened, not with a full memory (1).
- A one-column export with NULLs keeps its number of rows (1).
- `12345678901234567890.123456789` and `1e400` in JSON keep their text (2).
- Postal codes such as `01234`, and numbers too large for `bigint`, are not damaged by the suggested type (3).

## Files

- Create `server/src/import/mod.rs`: the public types, `Reader`, names, limits.
- Create `server/src/import/csv.rs`: the CSV state machine, `guess_delimiter`.
- Create `server/src/import/json.rs`: splitting a list and lines, reading one object.
- Create `server/src/import/detect.rs`: `Kind`, `Detector`.
- Modify `server/src/lib.rs` (`pub mod import;`), `server/Cargo.toml`, `docs/ROADMAP.md`.
- Test `server/tests/import.rs`. It needs no database.

## Interfaces

```rust
// import/mod.rs
pub const MAX_COLUMNS: usize = 1600;
pub const MAX_ROW: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Format { Csv(Csv), Json, Jsonl }

/// Missing fields take the defaults of the spec.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Csv {
    pub delimiter: char,
    /// `None` when no field is quoted.
    pub quote: Option<char>,
    /// `None` when a quote is escaped by doubling it.
    pub escape: Option<char>,
    pub header: bool,
    pub null_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Null,
    Text(String),
    /// A JSON number, as it was written.
    Number(String),
    Bool(bool),
    /// A JSON object or list, as it was written.
    Json(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Counts the rows of data from 1, invalid ones included.
    pub number: u64,
    /// The line of the file where the row starts, from 1.
    pub line: u64,
    /// In the order of `Reader::columns`, or why the row is invalid. JSON rows end at the
    /// last column known when they were read.
    pub values: Result<Vec<Value>, String>,
}

/// Why the rest of a file cannot be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Broken { pub line: u64, pub message: String }

impl Reader {
    /// Fails when the options contradict each other.
    pub fn new(format: &Format) -> Result<Reader, String>;
    /// Takes the next part and calls `each` with every row that it completes.
    pub fn push(&mut self, part: &[u8], each: impl FnMut(Row)) -> Result<(), Broken>;
    /// Ends the file. Its last row comes only now when no line break follows it.
    pub fn finish(&mut self, each: impl FnMut(Row)) -> Result<(), Broken>;
    /// Unique names. Grows while a JSON file is read.
    pub fn columns(&self) -> &[String];
}

// import/csv.rs
/// The likeliest delimiter: the commonest of `,` `;` tab and `|` outside quotes in the first line.
pub fn guess_delimiter(start: &[u8], quote: Option<char>) -> char;

// import/detect.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind { Boolean, Bigint, Numeric, Date, Timestamp, Timestamptz, Uuid, Jsonb, Text }

impl Detector {
    /// `typed` when the file tells text from numbers, as JSON does.
    pub fn new(typed: bool) -> Detector;
    pub fn add(&mut self, value: &Value);
    /// `Text` when there was no value but NULL.
    pub fn kind(&self) -> Kind;
}
```

Rows are handed over one by one, because they can take far more memory than
their text: an empty JSON object stands for a value in every column. Rows before
a mistake arrive before the `Broken` is returned. From then on, `push` and
`finish` return the same `Broken` again.

## Task 1: CSV

- [ ] Write the helper every test uses. It reads the text whole, one byte at a time, and split in two at every byte, and asserts that columns, rows and `Broken` are the same each time:

```rust
fn read(format: &Format, text: &[u8]) -> (Vec<String>, Vec<Row>, Option<Broken>)
```

- [ ] Write the tests, see them fail, then write `mod.rs` and `csv.rs`:

| Test | Input (default options unless said) | Expected |
|---|---|---|
| `csv_values` | `a,b\r\n1,"x, ""y"""\r\n,""\r\n` | columns a, b; `1`, `x, "y"`; NULL, empty text |
| `lines_end_in_three_ways` | `a\n1\r2\r\n3` | 1, 2, 3 on lines 2, 3, 4 |
| `line_breaks_in_quotes_are_kept_and_counted` | a field with LF, CRLF and CR in quotes, then another row | the text unchanged; the right line for the next row |
| `a_byte_order_mark_is_ignored` | EF BB BF, then a quoted first name | the name without mark and quotes |
| `quotes_inside_a_plain_field_are_ordinary` | `a\n5" pipe` | `5" pipe` |
| `text_after_a_closing_quote_stops` | `a,b\n1,2\n"x"y,3` | one row, then broken on line 3 |
| `an_open_quote_names_its_line` | a quote opened on line 3 and never closed | broken on line 3 |
| `a_row_has_a_limit` | an open quote and more than `MAX_ROW` bytes, in 64 KB parts | broken before the end, on the line of the row |
| `a_backslash_can_escape` | escape `\`: `"a\"b\\c\d"` | `a"b\c\d` |
| `without_quotes_every_quote_is_ordinary` | quote none: `"a",b` | `"a"` with its quotes |
| `null_has_a_text_of_its_own` | NULL text `NULL`: `NULL,"NULL",` | NULL, text `NULL`, empty text |
| `rows_of_the_wrong_length_are_invalid` | 2 columns, rows of 1, 3 and 2 values | invalid, invalid, valid; the messages give both numbers; numbers and lines stay right |
| `empty_lines_are_rows_only_in_one_column` | one column: `a\n1\n\n2\n`; two columns with an empty line | 1, NULL, 2; the empty line skipped |
| `names_are_unique` | header ` id ,,id,id_2,id` | id, column_2, id_3, id_2, id_4 |
| `without_a_header_columns_are_numbered` | header off | column_1, column_2; the first row is data |
| `columns_have_a_limit` | a first row of 1,601 values | broken on line 1 |
| `a_zero_byte_makes_a_row_invalid` | a field with `\0` | invalid, says that Postgres cannot store it |
| `text_must_be_utf8` | byte FF in a field | broken |
| `options_must_not_contradict` | delimiter equal to quote, a line break as delimiter, `é` as delimiter, escape without quote | `Reader::new` fails with a sentence for each |
| `options_have_defaults` | JSON `{"type":"csv"}`, and `"quote":null` | the defaults of the spec; no quote |
| `a_delimiter_is_guessed` | `a;b;c`, a tab file, `"a,b";c`, `one` | `;`, tab, `;`, `,` |

How the state machine works:

- States of a field: `Start`, `Plain`, `Quoted`, `Escaped`, `Closed`. A CR ends the row and marks that an LF right after it belongs to it. The flag must survive the end of a part.
- When escape and quote are the same, a quote in `Quoted` goes to `Closed`, and a quote in `Closed` adds one and goes back. When they differ, `Escaped` adds the escape too unless a quote or an escape follows.
- `finish` ends an open field. `Start` without earlier fields means that there is no further row.
- A name that repeats takes the first free number from 2, and never one that another heading already uses. This is the rule of `unique` in `pg/export.rs`.

- [ ] Run `docker compose -f compose.test.yaml run --rm cargo test --locked --test import`. All pass. Commit.

## Task 2: JSON and JSONL

- [ ] Write the tests with the same helper, see them fail, then write `json.rs`:

| Test | Input | Expected |
|---|---|---|
| `json_values` | a list with a string with escapes and an emoji, a number, a boolean, null, an object, a list | one row with `Text`, `Number`, `Bool`, `Null`, `Json`, `Json`; the inner text as it was written |
| `numbers_keep_every_digit` | `12345678901234567890.123456789`, `1e400`, `-0.10` | the same text |
| `columns_come_in_order_of_appearance` | `{"b":1}`, `{"a":2,"b":3}` | columns b, a; rows [1], [3, 2] |
| `brackets_in_text_do_not_count` | texts with `}`, `]`, `\"` and `\\` | one row each |
| `json_lines` | JSONL with CRLF, an empty line and no line break at the end | the rows, on the right lines |
| `a_bad_line_is_one_invalid_row` | JSONL: good, `{"a":`, `5`, `[1]`, good | valid, three invalid, valid; no column comes from a bad line |
| `a_repeated_name_makes_a_row_invalid` | `{"a":1,"a":2}` in both formats | invalid, names `a` |
| `json_must_be_a_list_of_objects` | `{"a":1}`, `[1]`, `[{}{}]`, `[{},]`, `[{}] x`, `[{}`, empty | broken, with the line. For the first, the message names JSONL |
| `an_empty_list_has_no_rows` | `[]`, `[ ]` | no rows, no columns |
| `an_empty_object_is_a_row` | `[{}, {"a":1}]` | a row without values, then 1 |
| `json_rows_have_limits` | an object of more than `MAX_ROW` bytes in parts; 1,601 names over several rows | broken |
| `a_zero_character_in_json_is_invalid` | a text with `\u0000` | invalid |

How it works:

- A list is split by counting brackets outside texts. Each object is then read by `serde_json` into names and `Box<RawValue>` with a visitor that keeps the order, so that a mistake inside is found there.
- Read the whole object before adding its names to the columns.
- A mistake in a JSON list gives the line of the mistake, and an unfinished file the line where it ends.

- [ ] Run the same command. All pass. Commit.

## Task 3: suggested types

- [ ] Write the tests, see them fail, then write `detect.rs`:

| Test | Values | Kind |
|---|---|---|
| `types_from_text` | `t`, `FALSE` | boolean |
| | `1`, `-20`, NULL | bigint |
| | `1`, `2.50`, `1e5`; and `9223372036854775808` | numeric |
| | `2024-02-29` | date |
| | `2024-02-29`, `2024-01-01T10:00`, `2024-01-01 10:00:59.123456` | timestamp |
| | `2024-01-01T10:00:00Z`, `2024-01-01 10:00:00+05:30`, `…-03` | timestamptz |
| | a UUID in either case | uuid |
| | `{"a":1}`, `[1]` | jsonb |
| `values_that_would_change_are_text` | `01234`; `+5`; `0`, `yes`; `2023-02-29`; `2024-13-01`; `25:00` as the hour; seven digits of a second; `{1,2}`; a time with a zone beside one without; empty text; ` 1` | text |
| `no_values_are_text` | only NULL | text |
| `json_says_what_is_text` | typed: `Text("5")`; `Text("true")`; `Number` 5; `Bool`; `Json`; `Text("2024-02-29")`; `Number` beside `Text` | text; text; bigint; boolean; jsonb; date; text |

- Two kinds meet in the wider one: bigint and numeric in numeric, date and timestamp in timestamp, anything else in text. Text stays text, so later values need no look.

- [ ] Run the whole check: format, clippy, `cargo test --locked`. Commit.
- [ ] Set row 1.1 of `docs/ROADMAP.md` to "In progress", with the spec linked and what remains.
