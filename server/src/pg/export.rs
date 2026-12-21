//! Writes rows as CSV or JSON.

use super::event::ColumnInfo;
use serde::Deserialize;
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Format {
    Csv,
    Json,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Format::Csv => "csv",
            Format::Json => "json",
        }
    }

    pub fn content_type(self) -> &'static str {
        match self {
            Format::Csv => "text/csv; charset=utf-8",
            Format::Json => "application/json",
        }
    }
}

/// How a column's text becomes JSON.
#[derive(Clone, Copy)]
enum Kind {
    Number,
    Boolean,
    Json,
    Text,
}

struct Column {
    /// The CSV heading, or the JSON key with its colon.
    head: Vec<u8>,
    kind: Kind,
}

pub struct Encoder {
    format: Format,
    columns: Vec<Column>,
    first: bool,
}

impl Encoder {
    pub fn new(format: Format, columns: &[ColumnInfo]) -> Encoder {
        let head = |name: String| match format {
            Format::Csv => csv(&name),
            Format::Json => [json(&name), b":".to_vec()].concat(),
        };
        let names = match format {
            Format::Csv => columns.iter().map(|c| c.name.clone()).collect(),
            Format::Json => unique(columns),
        };
        let columns = columns.iter().zip(names).map(|(column, name)| Column {
            head: head(name),
            kind: match column.type_name.as_str() {
                "int2" | "int4" | "int8" | "numeric" | "float4" | "float8" | "oid" => Kind::Number,
                "bool" => Kind::Boolean,
                "json" | "jsonb" => Kind::Json,
                _ => Kind::Text,
            },
        });
        Encoder { format, columns: columns.collect(), first: true }
    }

    pub fn head(&self) -> Vec<u8> {
        match self.format {
            Format::Csv => line(self.columns.iter().map(|c| c.head.clone())),
            Format::Json => b"[\n".to_vec(),
        }
    }

    pub fn row(&mut self, values: &[Option<&str>]) -> Vec<u8> {
        if self.format == Format::Csv {
            return line(values.iter().map(|value| value.map_or(Vec::new(), csv)));
        }
        let mut out = if self.first { Vec::new() } else { b",\n".to_vec() };
        self.first = false;
        out.push(b'{');
        for (i, (column, value)) in self.columns.iter().zip(values).enumerate() {
            if i > 0 {
                out.push(b',');
            }
            out.extend(&column.head);
            match (column.kind, value) {
                (_, None) => out.extend(b"null"),
                (Kind::Number, Some(text)) if is_json_number(text) => out.extend(text.as_bytes()),
                (Kind::Boolean, Some("t")) => out.extend(b"true"),
                (Kind::Boolean, Some("f")) => out.extend(b"false"),
                (Kind::Json, Some(text)) if is_json(text) => out.extend(text.as_bytes()),
                (_, Some(text)) => out.extend(json(text)),
            }
        }
        out.push(b'}');
        out
    }

    pub fn tail(&self) -> Vec<u8> {
        match self.format {
            Format::Csv => Vec::new(),
            Format::Json if self.first => b"]\n".to_vec(),
            Format::Json => b"\n]\n".to_vec(),
        }
    }
}

fn line(fields: impl Iterator<Item = Vec<u8>>) -> Vec<u8> {
    let mut out = fields.collect::<Vec<_>>().join(&b',');
    out.extend(b"\r\n");
    out
}

/// NULL is an empty field, so an empty text gets quotes.
fn csv(text: &str) -> Vec<u8> {
    let edge = |c: Option<char>| c.is_some_and(char::is_whitespace);
    let plain = !text.is_empty()
        && !text.contains(['"', ',', '\r', '\n'])
        && !edge(text.chars().next())
        && !edge(text.chars().next_back());
    match plain {
        true => text.as_bytes().to_vec(),
        false => format!("\"{}\"", text.replace('"', "\"\"")).into_bytes(),
    }
}

fn json(text: &str) -> Vec<u8> {
    serde_json::to_vec(text).unwrap_or_default()
}

/// Only NaN and the infinities are not numbers in JSON.
fn is_json_number(text: &str) -> bool {
    text.ends_with(|c: char| c.is_ascii_digit())
}

/// Always true for whole values. The browser may hold only the start of a long one.
fn is_json(text: &str) -> bool {
    serde_json::from_str::<serde::de::IgnoredAny>(text).is_ok()
}

/// Numbers repeated names, because a JSON object can hold each name only once.
fn unique(columns: &[ColumnInfo]) -> Vec<String> {
    let given: HashSet<&str> = columns.iter().map(|c| c.name.as_str()).collect();
    let mut used = HashSet::new();
    let name = |column: &ColumnInfo| {
        let mut name = column.name.clone();
        let mut n = 2;
        while !used.insert(name.clone()) {
            name = format!("{}_{n}", column.name);
            while given.contains(name.as_str()) {
                n += 1;
                name = format!("{}_{n}", column.name);
            }
            n += 1;
        }
        name
    };
    columns.iter().map(name).collect()
}
