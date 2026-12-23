//! Reads rows from a file that arrives in parts.

pub mod csv;
pub mod detect;
mod json;

use serde::Deserialize;
use std::mem;

/// The most columns that a Postgres table can have.
pub const MAX_COLUMNS: usize = 1600;
/// The most bytes in one row, so that a forgotten quote cannot fill the memory.
pub const MAX_ROW: usize = 16 * 1024 * 1024;

const BYTE_ORDER_MARK: &[u8] = b"\xef\xbb\xbf";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Format {
    Csv(Csv),
    Json,
    Jsonl,
}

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

impl Default for Csv {
    fn default() -> Csv {
        Csv {
            delimiter: ',',
            quote: Some('"'),
            escape: None,
            header: true,
            null_text: String::new(),
        }
    }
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
pub struct Broken {
    pub line: u64,
    pub message: String,
}

impl Broken {
    fn new(line: u64, message: impl Into<String>) -> Broken {
        Broken { line, message: message.into() }
    }

    fn too_large(line: u64) -> Broken {
        Broken::new(line, format!("The row is larger than {} MB.", MAX_ROW / 1024 / 1024))
    }

    fn too_many_columns(line: u64) -> Broken {
        Broken::new(
            line,
            format!("The file has more than {MAX_COLUMNS} columns, which Postgres does not allow."),
        )
    }

    fn not_utf8(line: u64) -> Broken {
        Broken::new(line, "The row holds bytes that are not UTF-8 text.")
    }
}

/// What was read so far, in any format.
#[derive(Default)]
struct Table {
    columns: Vec<String>,
    /// Complete, but not yet returned.
    rows: Vec<Row>,
    count: u64,
}

impl Table {
    fn add(&mut self, line: u64, values: Result<Vec<Value>, String>) {
        self.count += 1;
        self.rows.push(Row { number: self.count, line, values });
    }
}

enum Parser {
    Csv(Box<csv::Parser>),
    Json(json::List),
    Jsonl(json::Lines),
}

impl Parser {
    fn push(&mut self, part: &[u8], table: &mut Table) -> Result<(), Broken> {
        match self {
            Parser::Csv(parser) => parser.push(part, table),
            Parser::Json(parser) => parser.push(part, table),
            Parser::Jsonl(parser) => parser.push(part, table),
        }
    }

    fn finish(&mut self, table: &mut Table) -> Result<(), Broken> {
        match self {
            Parser::Csv(parser) => parser.finish(table),
            Parser::Json(parser) => parser.finish(table),
            Parser::Jsonl(parser) => parser.finish(table),
        }
    }
}

/// Reads one file. The bytes must be UTF-8.
pub struct Reader {
    parser: Parser,
    table: Table,
    /// How much of the byte order mark was found.
    mark: usize,
    broken: Option<Broken>,
}

impl Reader {
    /// Fails when the options contradict each other.
    pub fn new(format: &Format) -> Result<Reader, String> {
        let parser = match format {
            Format::Csv(options) => Parser::Csv(Box::new(csv::Parser::new(options)?)),
            Format::Json => Parser::Json(json::List::new()),
            Format::Jsonl => Parser::Jsonl(json::Lines::new()),
        };
        Ok(Reader { parser, table: Table::default(), mark: 0, broken: None })
    }

    /// Takes the next part and returns the rows that it completes.
    ///
    /// Rows take more memory than their text, so a large part is best given in slices. Rows
    /// before a mistake are returned first, and the mistake by the next call.
    pub fn push(&mut self, part: &[u8]) -> Result<Vec<Row>, Broken> {
        self.run(|reader| reader.read(part))
    }

    /// Ends the file. Returns the last row when no line break follows it.
    pub fn finish(&mut self) -> Result<Vec<Row>, Broken> {
        self.run(|reader| {
            reader.end_mark()?;
            reader.parser.finish(&mut reader.table)
        })
    }

    /// Unique names. Grows while a JSON file is read.
    pub fn columns(&self) -> &[String] {
        &self.table.columns
    }

    fn run(
        &mut self,
        work: impl FnOnce(&mut Reader) -> Result<(), Broken>,
    ) -> Result<Vec<Row>, Broken> {
        if let Some(broken) = &self.broken {
            return Err(broken.clone());
        }
        self.broken = work(self).err();
        let rows = mem::take(&mut self.table.rows);
        match &self.broken {
            Some(broken) if rows.is_empty() => Err(broken.clone()),
            _ => Ok(rows),
        }
    }

    fn read(&mut self, mut part: &[u8]) -> Result<(), Broken> {
        while let (Some(expected), Some((byte, rest))) =
            (BYTE_ORDER_MARK.get(self.mark), part.split_first())
        {
            if byte != expected {
                self.end_mark()?;
                break;
            }
            self.mark += 1;
            part = rest;
        }
        self.parser.push(part, &mut self.table)
    }

    /// Reads bytes that only began like a byte order mark as text.
    fn end_mark(&mut self) -> Result<(), Broken> {
        let found = mem::replace(&mut self.mark, BYTE_ORDER_MARK.len());
        match BYTE_ORDER_MARK.split_at_checked(found) {
            Some((text, [_, ..])) => self.parser.push(text, &mut self.table),
            _ => Ok(()),
        }
    }
}
