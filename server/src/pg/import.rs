//! Appends the rows of a file to a table, completely or not at all.
//!
//! The rows go into a temporary table of texts first. One statement then moves them, so that
//! every row can be judged before any of them is written.

mod check;

use super::{
    catalog::{self, TableMeta},
    connect::{ConnConfig, Connected},
    edit::{self, quote},
    event::{FailKind, PgFail},
};
use crate::import::{Broken, Format, Reader, Row, Value, json::each_item};
use futures_util::SinkExt;
use serde::{Deserialize, Serialize};
use std::{
    borrow::Cow,
    collections::HashSet,
    io::{Cursor, Write},
    mem,
    pin::pin,
    sync::{
        Arc, Mutex as SyncMutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::Mutex;
use tokio_postgres::{CancelToken, Client, Statement, error::SqlState, types::Type};
use tokio_postgres_rustls::MakeRustlsConnect;

/// About how much text goes to Postgres at a time.
const PIECE: usize = 64 * 1024;
/// How long a statement gets to stop before it is asked again.
const CANCEL_AGAIN: Duration = Duration::from_secs(1);
/// The most invalid values that are described.
const MAX_PROBLEMS: usize = 1000;
/// The most bytes in one description, because Postgres repeats the whole value in some.
const MAX_MESSAGE: usize = 500;
/// The most dimensions that an array of Postgres can have.
const MAX_DIMENSIONS: usize = 6;
/// The temporary table.
const STAGE: &str = "pg_temp.rustgres_import";

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub schema: String,
    pub table: String,
    pub format: Format,
    pub columns: Vec<Mapped>,
    /// All names that the preview showed. Others are reported, because nobody chose to leave
    /// them out.
    pub seen: Vec<String>,
}

/// Which column of the file goes to which column of the table.
#[derive(Debug, Clone, Deserialize)]
pub struct Mapped {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Progress {
    /// How many rows of the file were read so far.
    pub rows: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Problem {
    pub row: u64,
    pub line: u64,
    /// The name in the file. Absent when the row as a whole is wrong.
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

impl Problems {
    /// Adds a row with one mistake.
    fn add(&mut self, row: u64, line: u64, column: Option<&str>, message: &str) {
        self.rows += 1;
        if self.first.len() < MAX_PROBLEMS {
            let column = column.map(str::to_owned);
            self.first.push(Problem { row, line, column, message: shorten(message) });
        }
    }
}

fn shorten(message: &str) -> String {
    match message.get(..message.floor_char_boundary(MAX_MESSAGE)) {
        Some(start) if start.len() < message.len() => format!("{start}…"),
        _ => message.to_owned(),
    }
}

/// A name that the preview did not show, so that its values were left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Unexpected {
    pub name: String,
    /// How many rows have a value for it.
    pub rows: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Outcome {
    pub read: u64,
    /// Fewer than were read when a trigger or rule of the table skipped some.
    pub inserted: u64,
    pub unexpected: Vec<Unexpected>,
}

#[derive(Debug)]
pub enum ImportFail {
    Pg(PgFail),
    Broken(Broken),
    Invalid(Problems),
    Refused(String),
    /// Nothing happened, and the import is still open.
    OutOfOrder {
        expected: u64,
    },
    /// The import was finished, undone or has failed.
    Ended,
}

impl From<PgFail> for ImportFail {
    fn from(fail: PgFail) -> Self {
        match fail.kind {
            FailKind::Rejected => ImportFail::Refused(fail.message),
            _ => ImportFail::Pg(fail),
        }
    }
}

impl From<tokio_postgres::Error> for ImportFail {
    fn from(e: tokio_postgres::Error) -> Self {
        ImportFail::Pg(e.into())
    }
}

/// One import. It has a connection of its own and one transaction, which stays open until the
/// import ends.
pub struct Import {
    sql: String,
    token: CancelToken,
    tls: MakeRustlsConnect,
    lost: Arc<SyncMutex<Option<PgFail>>>,
    cancelled: AtomicBool,
    last_used: SyncMutex<Instant>,
    stage: Mutex<Stage>,
}

enum Stage {
    Open(Box<Open>),
    /// Nothing was written.
    Undone,
    /// The connection was lost during `COMMIT`, so nobody can tell.
    Unknown,
    Committed(Outcome),
}

impl Stage {
    /// Takes the open import out, and leaves `Undone`. Work that fails or is dropped halfway then
    /// drops the connection, so that a file read in part can never be committed.
    fn take(&mut self) -> Result<Box<Open>, ImportFail> {
        match mem::replace(self, Stage::Undone) {
            Stage::Open(open) => Ok(open),
            ended => {
                *self = ended;
                Err(ImportFail::Ended)
            }
        }
    }
}

struct Open {
    client: Client,
    copy: Statement,
    reader: Reader,
    rows: Rows,
    /// The number of the next part.
    next: u64,
}

impl Import {
    pub async fn begin(config: &ConnConfig, request: Request) -> Result<Import, ImportFail> {
        check_choice(&request)?;
        if config.read_only {
            return Err(ImportFail::Refused("This connection is read-only.".into()));
        }
        let reader = Reader::new(&request.format).map_err(ImportFail::Refused)?;
        let Connected { client, tls, lost, .. } = config.connect().await?;
        let (meta, targets) = describe(&client, &request).await?;
        begin_transaction(&client, targets.len()).await?;
        let copy = client.prepare(&format!("COPY {STAGE} FROM STDIN")).await?;
        let rows = Rows {
            header: matches!(request.format, Format::Csv(_)),
            seen: request.seen.into_iter().collect(),
            targets,
            known: 0,
            unexpected: Vec::new(),
            read: 0,
            problems: Problems::default(),
        };
        Ok(Import {
            sql: insert_sql(&meta, &rows.targets),
            token: client.cancel_token(),
            tls,
            lost,
            cancelled: AtomicBool::new(false),
            last_used: SyncMutex::new(Instant::now()),
            stage: Mutex::new(Stage::Open(Box::new(Open { client, copy, reader, rows, next: 0 }))),
        })
    }

    /// What `finish` will run.
    pub fn sql(&self) -> &str {
        &self.sql
    }

    /// Takes the next part of the file. The first one has the number 0.
    pub async fn part(&self, number: u64, part: &[u8]) -> Result<Progress, ImportFail> {
        let mut stage = self.stage.lock().await;
        let mut open = stage.take()?;
        if number != open.next {
            let expected = open.next;
            *stage = Stage::Open(open);
            return Err(ImportFail::OutOfOrder { expected });
        }
        self.copy(&mut open, Some(part)).await?;
        if open.rows.header && open.rows.known > 0 {
            open.rows.check_names()?;
        }
        open.next += 1;
        let progress = Progress { rows: open.rows.read };
        *stage = Stage::Open(open);
        self.touch();
        Ok(progress)
    }

    /// Writes the rows to the table. Asking again after it worked gives the same answer.
    pub async fn finish(&self) -> Result<Outcome, ImportFail> {
        let mut stage = self.stage.lock().await;
        if let Stage::Committed(outcome) = &*stage {
            return Ok(outcome.clone());
        }
        let mut open = stage.take()?;
        self.copy(&mut open, None).await?;
        let Open { client, mut rows, .. } = *open;
        // A file in which every row is invalid may have no names either.
        if rows.problems.rows == 0 {
            rows.check_names()?;
        }
        self.check(&client, &mut rows).await?;
        if rows.problems.rows > 0 {
            return Err(ImportFail::Invalid(rows.problems));
        }
        let inserted = self.step(client.execute(&self.sql, &[])).await?;
        let outcome = Outcome { read: rows.read, inserted, unexpected: rows.unexpected() };
        self.go_on()?;
        // From here on only the answer of Postgres tells how it ended.
        *stage = Stage::Unknown;
        match client.batch_execute("COMMIT").await {
            Ok(()) => {
                *stage = Stage::Committed(outcome.clone());
                self.touch();
                Ok(outcome)
            }
            Err(e) => {
                let mut fail = self.fail(e);
                if fail.kind == FailKind::Connection {
                    fail.message = format!(
                        "The connection was lost while Postgres was saving the rows, so they may \
                         be in the table or not. Look before you import them again. ({})",
                        fail.message
                    );
                } else {
                    *stage = Stage::Undone;
                }
                Err(fail.into())
            }
        }
    }

    /// Undoes everything. False when the import was already committed, or may have been because
    /// the connection was lost at that moment.
    pub async fn cancel(&self) -> bool {
        // Work that runs sees this before its next statement, and the lock is free only after
        // that work has ended. So the import is either committed by then, or never will be.
        self.cancelled.store(true, Ordering::SeqCst);
        let mut lock = pin!(self.stage.lock());
        let mut stage = loop {
            // A request that arrives between two statements has no effect, so repeat it.
            let ask = async {
                let _ = self.token.cancel_query(self.tls.clone()).await;
                tokio::time::sleep(CANCEL_AGAIN).await;
            };
            tokio::select! {
                biased;
                stage = &mut lock => break stage,
                () = ask => {}
            }
        };
        // Without its connection the transaction is rolled back.
        drop(stage.take());
        matches!(*stage, Stage::Undone)
    }

    /// Counts the idle time from now. Work does this at its end, before others can see that it has
    /// ended.
    pub(super) fn touch(&self) {
        *self.last_used.lock().unwrap_or_else(PoisonError::into_inner) = Instant::now();
    }

    /// How long nobody has used the import. Zero while something runs.
    pub(super) fn idle(&self) -> Duration {
        match self.stage.try_lock() {
            Ok(_free) => self.last_used.lock().unwrap_or_else(PoisonError::into_inner).elapsed(),
            Err(_) => Duration::ZERO,
        }
    }

    /// Reads the next part, or the end of the file, and sends its rows to Postgres.
    async fn copy(&self, open: &mut Open, part: Option<&[u8]>) -> Result<(), ImportFail> {
        let Open { client, copy, reader, rows, .. } = open;
        let sink = self.step(client.copy_in::<_, Cursor<Vec<u8>>>(&*copy)).await?;
        let mut sink = pin!(sink);
        let mut text = Vec::new();
        match part {
            Some(part) => {
                // A row such as `{}` takes far more space here than in the file, so read little
                // at a time when there are many columns.
                let size = (PIECE / rows.targets.len().max(1)).max(1024);
                for slice in part.chunks(size) {
                    let read = reader.push(slice, |names, row| rows.add(names, row, &mut text));
                    read.map_err(ImportFail::Broken)?;
                    if text.len() >= PIECE {
                        self.step(sink.send(Cursor::new(mem::take(&mut text)))).await?;
                    }
                }
            }
            None => {
                let read = reader.finish(|names, row| rows.add(names, row, &mut text));
                read.map_err(ImportFail::Broken)?;
            }
        }
        // A CSV file may have names but no rows.
        rows.learn(reader.columns());
        if !text.is_empty() {
            self.step(sink.send(Cursor::new(text))).await?;
        }
        self.step(sink.finish()).await?;
        Ok(())
    }

    /// Runs one statement, unless the user has cancelled.
    async fn step<T>(
        &self,
        work: impl Future<Output = Result<T, tokio_postgres::Error>>,
    ) -> Result<T, ImportFail> {
        self.go_on()?;
        work.await.map_err(|e| self.fail(e).into())
    }

    fn go_on(&self) -> Result<(), ImportFail> {
        match self.cancelled.load(Ordering::SeqCst) {
            true => Err(cancelled().into()),
            false => Ok(()),
        }
    }

    /// Describes an error, preferring the reason the connection was lost.
    fn fail(&self, e: tokio_postgres::Error) -> PgFail {
        let lost = self.lost.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(reason) = lost.as_ref().filter(|_| e.is_closed()) {
            return PgFail { kind: FailKind::Connection, ..reason.clone() };
        }
        let fail = PgFail::from(e);
        match fail.is(&SqlState::QUERY_CANCELED) && self.cancelled.load(Ordering::SeqCst) {
            true => cancelled(),
            false => fail,
        }
    }
}

fn cancelled() -> PgFail {
    PgFail::new(FailKind::Cancelled, "The import was cancelled, and nothing was written.")
}

/// Refuses what no table can take.
fn check_choice(request: &Request) -> Result<(), ImportFail> {
    if request.columns.is_empty() {
        return Err(ImportFail::Refused("Choose at least one column.".into()));
    }
    let (mut from, mut to) = (HashSet::new(), HashSet::new());
    for column in &request.columns {
        let twice = |name, of| format!("The column {name} of the {of} was chosen twice.");
        if !to.insert(&column.to) {
            return Err(ImportFail::Refused(twice(&column.to, "table")));
        }
        if !from.insert(&column.from) {
            return Err(ImportFail::Refused(twice(&column.from, "file")));
        }
    }
    Ok(())
}

/// Reads what the import needs to know about the table, in a transaction of its own.
async fn describe(
    client: &Client,
    request: &Request,
) -> Result<(TableMeta, Vec<Target>), ImportFail> {
    // Without a search path, Postgres writes the names of types in full.
    let settings = "BEGIN READ ONLY; SET LOCAL search_path = ''; SET LOCAL lock_timeout = '3s';
                    SET LOCAL statement_timeout = '30s'";
    client.batch_execute(settings).await?;
    let meta = catalog::table_meta(client, &request.schema, &request.table).await?;
    if meta.kind != "table" {
        let message = format!("Rows cannot be imported into a {}.", meta.kind);
        return Err(ImportFail::Refused(message));
    }
    let shapes = shapes(client, meta.oid).await?;
    client.batch_execute("COMMIT").await?;
    let typed = !matches!(request.format, Format::Csv(_));
    let target = |column: &Mapped| {
        let found = edit::find(&meta, &column.to)?;
        if !found.writable {
            return Err(format!("Postgres sets the column {} itself.", column.to));
        }
        let shape = shapes.iter().find(|shape| shape.column == column.to);
        let shape = shape.ok_or_else(|| format!("The table has no column {}.", column.to))?;
        if !shape.allowed {
            return Err(format!("This role may not insert into the column {}.", column.to));
        }
        Ok(Target {
            from: column.from.clone(),
            to: column.to.clone(),
            type_name: found.type_name.clone(),
            // A CSV file holds JSON and arrays as Postgres writes them.
            json: typed && shape.json,
            list: shape.delimiter.filter(|_| typed),
            shortens: shape.shortens,
            composite: shape.composite,
            place: None,
        })
    };
    let targets = request.columns.iter().map(target).collect::<Result<_, _>>();
    Ok((meta, targets.map_err(ImportFail::Refused)?))
}

/// How the values of a column are written.
struct Shape {
    column: String,
    /// Whether this role may insert into the column.
    allowed: bool,
    /// What stands between two elements, when the type is an array.
    delimiter: Option<char>,
    /// Whether the type, or that of the elements, is JSON.
    json: bool,
    /// Whether Postgres can shorten a text for this type without an error. It drops spaces at the
    /// end for `varchar`, and anything for the other two.
    shortens: bool,
    /// Whether it has fields.
    composite: bool,
}

/// Looks behind domains, for every column of a table.
async fn shapes(client: &Client, table: u32) -> Result<Vec<Shape>, tokio_postgres::Error> {
    let sql = "
        WITH RECURSIVE step AS (
            SELECT a.attnum, a.atttypid AS type, false AS list
            FROM pg_catalog.pg_attribute a
            WHERE a.attrelid = $1 AND a.attnum > 0 AND NOT a.attisdropped
            UNION ALL
            SELECT s.attnum, CASE t.typtype WHEN 'd' THEN t.typbasetype ELSE t.typelem END,
                   s.list OR t.typtype <> 'd'
            FROM step s JOIN pg_catalog.pg_type t ON t.oid = s.type
            WHERE t.typtype = 'd' OR (t.typcategory = 'A' AND t.typelem <> 0 AND NOT s.list)
        )
        SELECT a.attname::text, pg_catalog.has_column_privilege($1, a.attnum, 'INSERT'),
               s.list, t.typdelim::text, t.oid, t.typtype = 'c'
        FROM step s
        JOIN pg_catalog.pg_attribute a ON a.attrelid = $1 AND a.attnum = s.attnum
        JOIN pg_catalog.pg_type t ON t.oid = s.type
        WHERE t.typtype <> 'd' AND (s.list OR t.typcategory <> 'A' OR t.typelem = 0)";
    let rows = client.query_typed(sql, &[(&table, Type::OID)]).await?;
    let shape = |row: &tokio_postgres::Row| {
        let (list, oid): (bool, u32) = (row.get(2), row.get(4));
        let is = |types: &[Type]| types.iter().any(|kind| kind.oid() == oid);
        Shape {
            column: row.get(0),
            allowed: row.get(1),
            delimiter: row.get::<_, &str>(3).chars().next().filter(|_| list),
            json: is(&[Type::JSON, Type::JSONB]),
            shortens: !list && is(&[Type::VARCHAR, Type::NAME, Type::CHAR]),
            composite: !list && row.get::<_, bool>(5),
        }
    };
    Ok(rows.iter().map(shape).collect())
}

/// Opens the transaction of the import, with its temporary table.
async fn begin_transaction(client: &Client, columns: usize) -> Result<(), ImportFail> {
    client.batch_execute("BEGIN").await?;
    // Rustgres has a limit of its own. The last of these is new in Postgres 17.
    let limits = "
        SELECT pg_catalog.set_config(name, '0', true) FROM pg_catalog.pg_settings
        WHERE name IN ('statement_timeout', 'idle_in_transaction_session_timeout',
                       'transaction_timeout')";
    client.query_typed(limits, &[]).await?;
    let columns: String = (1..=columns).map(|n| format!(", c{n} text")).collect();
    let create = format!(
        "CREATE TEMPORARY TABLE rustgres_import (\"row\" bigint, line bigint{columns}) \
         ON COMMIT DROP"
    );
    client.batch_execute(&create).await.map_err(|e| {
        let mut fail = PgFail::from(e);
        if fail.is(&SqlState::INSUFFICIENT_PRIVILEGE) {
            fail.message = "This role may not create temporary tables, which an import needs. Ask \
                            for the TEMPORARY privilege on the database."
                .into();
        }
        ImportFail::Pg(fail)
    })
}

/// A temporary table is read in the order in which it was written, so that generated keys follow
/// the file.
fn insert_sql(meta: &TableMeta, targets: &[Target]) -> String {
    let names: Vec<String> = targets.iter().map(|target| quote(&target.to)).collect();
    let values = (1..).zip(targets).map(|(n, target)| format!("c{n}::{}", target.type_name));
    format!(
        "INSERT INTO {} ({})\nSELECT {}\nFROM {STAGE}",
        edit::target(meta),
        names.join(", "),
        values.collect::<Vec<_>>().join(", ")
    )
}

/// One chosen column.
struct Target {
    from: String,
    to: String,
    /// In full, with its length or precision.
    type_name: String,
    /// Whether the column, or the elements of its arrays, hold JSON that a text must be made into.
    json: bool,
    /// What stands between two elements, when a list becomes an array.
    list: Option<char>,
    /// Whether Postgres can shorten a text for this type without an error.
    shortens: bool,
    /// Whether the type has fields.
    composite: bool,
    /// Which column of the file it is, once that is known.
    place: Option<usize>,
}

impl Target {
    /// The text that Postgres reads as this value. Fails when it cannot store it.
    fn text<'a>(&self, value: &'a Value) -> Result<Option<Cow<'a, str>>, String> {
        Ok(Some(match (value, self.list) {
            (Value::Null, _) => return Ok(None),
            (Value::Json(list), Some(delimiter)) if list.starts_with('[') => {
                let mut out = String::new();
                self.array(list, delimiter, 1, &mut out)?;
                Cow::Owned(out)
            }
            // An array that was written as a text, as Postgres does.
            (Value::Text(text), Some(_)) => Cow::Borrowed(text),
            _ => self.plain(value),
        }))
    }

    fn plain<'a>(&self, value: &'a Value) -> Cow<'a, str> {
        match value {
            Value::Text(text) if self.json => Cow::Owned(serde_json::json!(text).to_string()),
            Value::Text(text) | Value::Number(text) | Value::Json(text) => Cow::Borrowed(text),
            Value::Bool(true) => Cow::Borrowed("true"),
            Value::Bool(false) => Cow::Borrowed("false"),
            Value::Null => Cow::Borrowed("NULL"),
        }
    }

    /// Writes a JSON list as an array.
    fn array(
        &self,
        list: &str,
        delimiter: char,
        dimension: usize,
        out: &mut String,
    ) -> Result<(), String> {
        out.push('{');
        let start = out.len();
        each_item(&self.from, list, |item| {
            if out.len() > start {
                out.push(delimiter);
            }
            match &item {
                Value::Null => out.push_str("NULL"),
                // Postgres refuses more dimensions, and says so.
                Value::Json(list)
                    if list.starts_with('[') && !self.json && dimension <= MAX_DIMENSIONS =>
                {
                    self.array(list, delimiter, dimension + 1, out)?;
                }
                _ => {
                    out.push('"');
                    for c in self.plain(&item).chars() {
                        if matches!(c, '"' | '\\') {
                            out.push('\\');
                        }
                        out.push(c);
                    }
                    out.push('"');
                }
            }
            Ok(())
        })?;
        out.push('}');
        Ok(())
    }
}

/// Turns the rows of the file into lines for `COPY`.
struct Rows {
    /// In the order of the columns of the temporary table.
    targets: Vec<Target>,
    /// Whether all names come before the first row.
    header: bool,
    seen: HashSet<String>,
    /// How many names of the file were looked at.
    known: usize,
    /// Which columns nobody has seen, and how many rows have a value for each.
    unexpected: Vec<(usize, Unexpected)>,
    read: u64,
    problems: Problems,
}

impl Rows {
    fn add(&mut self, names: &[String], row: Row, out: &mut Vec<u8>) {
        self.learn(names);
        let Row { number, line, values } = row;
        self.read = number;
        let values = match values {
            Ok(values) => values,
            Err(message) => return self.problems.add(number, line, None, &message),
        };
        let start = out.len();
        // Writing to memory cannot fail.
        let _ = write!(out, "{number}\t{line}");
        for target in &self.targets {
            out.push(b'\t');
            let value = target.place.and_then(|place| values.get(place));
            match target.text(value.unwrap_or(&Value::Null)) {
                Ok(None) => out.extend(b"\\N"),
                Ok(Some(text)) => escape(&text, out),
                Err(message) => {
                    out.truncate(start);
                    return self.problems.add(number, line, Some(&target.from), &message);
                }
            }
        }
        out.push(b'\n');
        for (place, unexpected) in &mut self.unexpected {
            let has_value = values.get(*place).is_some_and(|value| *value != Value::Null);
            unexpected.rows += u64::from(has_value);
        }
    }

    /// Finds out where the chosen columns are. A JSON file can have new names in any row.
    fn learn(&mut self, names: &[String]) {
        for (place, name) in names.iter().enumerate().skip(self.known) {
            if let Some(target) = self.targets.iter_mut().find(|target| target.from == *name) {
                target.place = Some(place);
            } else if !self.seen.contains(name) {
                self.unexpected.push((place, Unexpected { name: name.clone(), rows: 0 }));
            }
        }
        self.known = names.len();
    }

    fn check_names(&self) -> Result<(), ImportFail> {
        match self.targets.iter().find(|target| target.place.is_none()) {
            Some(Target { from, .. }) => {
                Err(ImportFail::Refused(format!("The file has no column \"{from}\".")))
            }
            None => Ok(()),
        }
    }

    fn unexpected(self) -> Vec<Unexpected> {
        self.unexpected.into_iter().map(|(_, unexpected)| unexpected).collect()
    }
}

/// Writes a value so that `COPY` reads it unchanged.
fn escape(text: &str, out: &mut Vec<u8>) {
    for byte in text.bytes() {
        match byte {
            b'\\' => out.extend(b"\\\\"),
            b'\t' => out.extend(b"\\t"),
            b'\n' => out.extend(b"\\n"),
            b'\r' => out.extend(b"\\r"),
            _ => out.push(byte),
        }
    }
}
