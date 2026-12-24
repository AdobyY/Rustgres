//! Reads CSV with a state machine, so that a part can end anywhere.

use super::{
    BYTE_ORDER_MARK, Broken, Csv, MAX_COLUMNS, MAX_EMPTY, MAX_ROW, Table, Value, append, clear,
    shorten,
};
use std::{
    collections::{HashMap, HashSet},
    str::Utf8Error,
};

/// Where in a field the next byte is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Start,
    Plain,
    Quoted,
    /// After an escape that is not the quote.
    Escaped,
    /// After a quote that ends the field, unless a second one follows.
    Closed,
}

struct Field {
    /// Where its text ends in `Parser::text`.
    end: usize,
    quoted: bool,
}

pub(super) struct Parser {
    delimiter: u8,
    quote: Option<u8>,
    /// The quote itself when it is escaped by doubling it.
    escape: Option<u8>,
    header: bool,
    null_text: String,
    /// Which bytes end a run of ordinary text outside and inside quotes.
    plain_ends: Box<[bool; 256]>,
    quoted_ends: Box<[bool; 256]>,

    state: State,
    /// The values of the unfinished row, one after another, without quotes and escapes.
    text: Vec<u8>,
    fields: Vec<Field>,
    /// How many fields of the row have ended, those that are not kept included.
    count: usize,
    /// How many fields are kept.
    width: usize,
    quoted: bool,
    /// How many bytes of the file the row takes.
    size: usize,
    line: u64,
    /// How many empty lines came before a first row that is not a header.
    empty: u64,
    row_line: u64,
    quote_line: u64,
    /// The byte before the next one. Tells whether an LF belongs to a CR.
    last: u8,
}

impl Parser {
    pub fn new(options: &Csv) -> Result<Parser, String> {
        let delimiter = ascii("delimiter", options.delimiter)?;
        let quote = options.quote.map(|c| ascii("quote", c)).transpose()?;
        let escape = options.escape.map(|c| ascii("escape", c)).transpose()?;
        if quote == Some(delimiter) {
            return Err("The delimiter and the quote must differ.".into());
        }
        if escape == Some(delimiter) {
            return Err("The delimiter and the escape must differ.".into());
        }
        if escape.is_some() && quote.is_none() {
            return Err("An escape works only inside quotes, so it needs a quote.".into());
        }
        let null_text = &options.null_text;
        if null_text.contains([options.delimiter, '\r', '\n'])
            || options.quote.is_some_and(|quote| null_text.starts_with(quote))
        {
            return Err("The NULL text can never match: it holds the delimiter or a line break, \
                        or starts with the quote."
                .into());
        }
        let escape = escape.or(quote);
        let ends = |bytes: [Option<u8>; 2]| {
            let is_end = |i| i == b'\r' || i == b'\n' || bytes.contains(&Some(i));
            Box::new(std::array::from_fn(|i| u8::try_from(i).is_ok_and(is_end)))
        };
        Ok(Parser {
            delimiter,
            quote,
            escape,
            header: options.header,
            null_text: null_text.clone(),
            plain_ends: ends([Some(delimiter), None]),
            quoted_ends: ends([quote, escape]),
            state: State::Start,
            text: Vec::new(),
            fields: Vec::new(),
            count: 0,
            width: MAX_COLUMNS,
            quoted: false,
            size: 0,
            line: 1,
            empty: 0,
            row_line: 1,
            quote_line: 1,
            last: 0,
        })
    }

    pub fn push(&mut self, mut part: &[u8], table: &mut Table) -> Result<(), Broken> {
        while let Some(&byte) = part.first() {
            let length = match self.state {
                State::Quoted => self.inside(byte, part)?,
                State::Escaped => self.escaped(byte)?,
                State::Start | State::Plain | State::Closed => self.outside(byte, part, table)?,
            };
            let (done, rest) = part.split_at(length);
            self.last = done.last().copied().unwrap_or(self.last);
            part = rest;
        }
        Ok(())
    }

    pub fn finish(&mut self, table: &mut Table) -> Result<(), Broken> {
        match self.state {
            State::Quoted | State::Escaped => {
                Err(Broken::new(self.quote_line, "The quote opened on this line is never closed."))
            }
            State::Start if self.count == 0 => Ok(()),
            _ => self.end_row(table),
        }
    }

    /// Reads the next bytes outside quotes. Like the two below, it returns how many it read.
    fn outside(&mut self, byte: u8, part: &[u8], table: &mut Table) -> Result<usize, Broken> {
        if byte == b'\n' && self.last == b'\r' {
            // The CR has ended the row already.
            return Ok(1);
        }
        if byte == b'\r' || byte == b'\n' {
            // In one column an empty line is a NULL. Elsewhere it is no row.
            if self.state != State::Start || self.count > 0 || table.columns.len() == 1 {
                self.end_row(table)?;
            } else if table.columns.is_empty() && !self.header {
                self.empty += 1;
                if self.empty > MAX_EMPTY {
                    let message =
                        format!("The file starts with more than {MAX_EMPTY} empty lines.");
                    return Err(Broken::new(self.line, message));
                }
            }
            self.line += 1;
            self.row_line = self.line;
            return Ok(1);
        }
        if byte == self.delimiter {
            self.take(1)?;
            self.end_field();
            if table.columns.is_empty() && self.count == MAX_COLUMNS {
                return Err(Broken::too_many_columns(self.row_line));
            }
            return Ok(1);
        }
        let is_quote = Some(byte) == self.quote;
        match self.state {
            State::Start if is_quote => {
                self.take(1)?;
                self.state = State::Quoted;
                self.quoted = true;
                self.quote_line = self.line;
                Ok(1)
            }
            State::Closed => {
                self.take(1)?;
                if !is_quote || self.escape != self.quote {
                    return Err(Broken::new(
                        self.line,
                        "There is text between a closing quote and the next delimiter.",
                    ));
                }
                self.keep(&[byte]);
                self.state = State::Quoted;
                Ok(1)
            }
            _ => {
                self.state = State::Plain;
                self.run(part, |parser| &parser.plain_ends)
            }
        }
    }

    fn inside(&mut self, byte: u8, part: &[u8]) -> Result<usize, Broken> {
        if Some(byte) == self.quote {
            self.take(1)?;
            self.state = State::Closed;
        } else if Some(byte) == self.escape {
            self.take(1)?;
            self.state = State::Escaped;
        } else if byte == b'\r' || byte == b'\n' {
            self.take(1)?;
            self.keep(&[byte]);
            if byte == b'\r' || self.last != b'\r' {
                self.line += 1;
            }
        } else {
            return self.run(part, |parser| &parser.quoted_ends);
        }
        Ok(1)
    }

    fn escaped(&mut self, byte: u8) -> Result<usize, Broken> {
        self.state = State::Quoted;
        if Some(byte) == self.quote || Some(byte) == self.escape {
            self.take(1)?;
            self.keep(&[byte]);
            return Ok(1);
        }
        // Before anything else it is ordinary text.
        let escape = self.escape;
        self.keep(escape.as_slice());
        Ok(0)
    }

    /// Reads ordinary text up to the next byte that means something.
    fn run(
        &mut self,
        part: &[u8],
        ends: impl Fn(&Parser) -> &[bool; 256],
    ) -> Result<usize, Broken> {
        let ends = ends(self);
        let length = part.iter().position(|&b| ends[usize::from(b)]).unwrap_or(part.len());
        let (text, _) = part.split_at(length);
        self.take(length)?;
        self.keep(text);
        Ok(length)
    }

    /// Counts bytes of the row, also those that are not kept, because an open quote may be
    /// among them.
    fn take(&mut self, length: usize) -> Result<(), Broken> {
        self.size += length;
        if self.size <= MAX_ROW {
            return Ok(());
        }
        let mut broken = Broken::too_large(self.row_line);
        if self.state == State::Quoted {
            let line = self.quote_line;
            broken.message += &format!(" Perhaps the quote opened on line {line} is never closed.");
        }
        Err(broken)
    }

    fn keep(&mut self, bytes: &[u8]) {
        if self.count < self.width {
            append(&mut self.text, bytes);
        }
    }

    fn end_field(&mut self) {
        if self.count < self.width {
            self.fields.push(Field { end: self.text.len(), quoted: self.quoted });
        }
        self.count += 1;
        self.quoted = false;
        self.state = State::Start;
    }

    fn end_row(&mut self, table: &mut Table) -> Result<(), Broken> {
        self.end_field();
        self.add_row(table)?;
        clear(&mut self.text);
        self.fields.clear();
        self.count = 0;
        self.size = 0;
        Ok(())
    }

    /// Adds the row to the table. The first one decides about the columns.
    fn add_row(&mut self, table: &mut Table) -> Result<(), Broken> {
        let not_utf8 = |_| Broken::not_utf8(self.row_line);
        if table.columns.is_empty() {
            self.width = self.count;
            if self.header {
                let names: Vec<&str> = self.texts().collect::<Result<_, _>>().map_err(not_utf8)?;
                if self.text.contains(&0) {
                    let message = "A column name holds a zero byte, which Postgres cannot store.";
                    return Err(Broken::new(self.row_line, message));
                }
                *table.columns = unique(&names);
                return Ok(());
            }
            *table.columns = unique(&vec![""; self.width]);
            if self.width == 1 {
                // Only now it is clear that they were rows.
                (1..=self.empty).for_each(|line| table.add(line, Ok(vec![self.unquoted("")])));
            }
        }
        let mut values = Vec::with_capacity(self.fields.len());
        for (text, field) in self.texts().zip(&self.fields) {
            let text = text.map_err(not_utf8)?;
            values.push(match field.quoted {
                true => Value::Text(text.to_owned()),
                false => self.unquoted(text),
            });
        }
        table.add(self.row_line, self.problem(table.columns).map_or(Ok(values), Err));
        Ok(())
    }

    fn unquoted(&self, text: &str) -> Value {
        match text == self.null_text {
            true => Value::Null,
            false => Value::Text(text.to_owned()),
        }
    }

    /// The kept values of the row.
    fn texts(&self) -> impl Iterator<Item = Result<&str, Utf8Error>> {
        let mut start = 0;
        self.fields.iter().map(move |field| {
            let bytes = self.text.get(start..field.end).unwrap_or_default();
            start = field.end;
            str::from_utf8(bytes)
        })
    }

    /// Why the row is invalid.
    fn problem(&self, columns: &[String]) -> Option<String> {
        if self.count != self.width {
            let s = if self.count == 1 { "" } else { "s" };
            return Some(format!("The row has {} value{s} instead of {}.", self.count, self.width));
        }
        let zero = self.text.iter().position(|&byte| byte == 0)?;
        let field = self.fields.partition_point(|field| field.end <= zero);
        let name = shorten(columns.get(field)?);
        Some(format!("The value of \"{name}\" holds a zero byte, which Postgres cannot store."))
    }
}

fn ascii(option: &str, c: char) -> Result<u8, String> {
    match u8::try_from(c) {
        Ok(b'\r' | b'\n') => Err(format!("The {option} cannot be a line break.")),
        Ok(byte) if byte.is_ascii() => Ok(byte),
        _ => Err(format!("The {option} must be an ASCII character.")),
    }
}

/// Trims names, makes up missing ones and numbers repeated ones.
fn unique(names: &[&str]) -> Vec<String> {
    let given: HashSet<&str> = names.iter().map(|name| name.trim()).collect();
    let mut used = HashSet::new();
    // The next number to try for each name, so that many equal names stay fast.
    let mut numbers = HashMap::new();
    let name = |(i, name): (usize, &&str)| {
        let (base, missing) = match name.trim() {
            "" => (format!("column_{}", i + 1), true),
            name => (name.to_owned(), false),
        };
        let mut name = base.clone();
        while used.contains(&name) || ((missing || name != base) && given.contains(name.as_str())) {
            let number = numbers.entry(base.clone()).or_insert(2);
            name = format!("{base}_{number}");
            *number += 1;
        }
        used.insert(name.clone());
        name
    };
    names.iter().enumerate().map(name).collect()
}

/// The likeliest delimiter: the commonest of `,` `;` tab and `|` outside quotes in the first line.
pub fn guess_delimiter(start: &[u8], quote: Option<char>) -> char {
    let candidates = [',', ';', '\t', '|'];
    let mut counts = [0; 4];
    let is_break = |byte: &u8| matches!(byte, b'\r' | b'\n');
    let text = start.strip_prefix(BYTE_ORDER_MARK).unwrap_or(start);
    let mut open = false;
    // A quote opens at the start of a field, and right after a closing one.
    let mut can_open = true;
    for byte in text.iter().skip_while(|byte| is_break(byte)) {
        let c = char::from(*byte);
        if Some(c) == quote && (open || can_open) {
            can_open = open;
            open = !open;
        } else if !open {
            if is_break(byte) {
                break;
            }
            let found = candidates.iter().zip(&mut counts).find(|(candidate, _)| **candidate == c);
            can_open = found.is_some();
            if let Some((_, count)) = found {
                *count += 1;
            }
        }
    }
    // The last of equal counts wins, so the comma comes last.
    let best = candidates.iter().zip(counts).rev().max_by_key(|(_, count)| *count);
    best.map_or(',', |(candidate, _)| *candidate)
}
