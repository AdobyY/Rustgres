use rustgres::import::{
    Broken, Csv, Format, MAX_COLUMNS, MAX_ROW, Reader, Row, Value, csv::guess_delimiter,
};
use serde_json::json;

type Outcome = (Vec<String>, Vec<Row>, Option<Broken>);

/// Reads the text whole, one byte at a time, and split in two at every byte.
fn read(format: &Format, text: &[u8]) -> Outcome {
    let whole = read_parts(format, [text]);
    assert_eq!(read_parts(format, text.chunks(1)), whole, "one byte at a time");
    for at in 0..=text.len() {
        let (start, end) = text.split_at(at);
        assert_eq!(read_parts(format, [start, end]), whole, "split at byte {at}");
    }
    whole
}

fn read_parts<'a>(format: &Format, parts: impl IntoIterator<Item = &'a [u8]>) -> Outcome {
    let mut reader = Reader::new(format).unwrap();
    let mut rows = Vec::new();
    let mut broken = None;
    for part in parts {
        match reader.push(part) {
            Ok(more) => rows.extend(more),
            Err(error) => {
                broken = Some(error);
                break;
            }
        }
    }
    match reader.finish() {
        Ok(more) if broken.is_none() => rows.extend(more),
        Ok(_) => panic!("a broken file ended well"),
        Err(error) => {
            assert!(broken.is_none_or(|earlier| earlier == error));
            assert_eq!(reader.push(b"1\n"), Err(error.clone()));
            assert_eq!(reader.finish(), Err(error.clone()));
            broken = Some(error);
        }
    }
    (reader.columns().to_vec(), rows, broken)
}

/// Reads a text without mistakes.
fn read_all(format: &Format, text: &str) -> (Vec<String>, Vec<Row>) {
    let (columns, rows, broken) = read(format, text.as_bytes());
    assert_eq!(broken, None);
    (columns, rows)
}

fn csv() -> Format {
    Format::Csv(Csv::default())
}

fn without_header() -> Format {
    Format::Csv(Csv { header: false, ..Csv::default() })
}

fn text(text: &str) -> Value {
    Value::Text(text.into())
}

fn row(number: u64, line: u64, values: &[Value]) -> Row {
    Row { number, line, values: Ok(values.to_vec()) }
}

/// Why a row is invalid.
fn reason(row: &Row) -> &str {
    row.values.as_ref().unwrap_err()
}

#[test]
fn csv_values() {
    let (columns, rows) = read_all(&csv(), "a,b\r\n1,\"x, \"\"y\"\"\"\r\n,\"\"\r\n");
    assert_eq!(columns, ["a", "b"]);
    assert_eq!(
        rows,
        [row(1, 2, &[text("1"), text("x, \"y\"")]), row(2, 3, &[Value::Null, text("")])]
    );
}

#[test]
fn lines_end_in_three_ways() {
    let (columns, rows) = read_all(&csv(), "a\n1\r2\r\n3");
    assert_eq!(columns, ["a"]);
    assert_eq!(rows, [row(1, 2, &[text("1")]), row(2, 3, &[text("2")]), row(3, 4, &[text("3")])]);
}

#[test]
fn line_breaks_in_quotes_are_kept_and_counted() {
    let (_, rows) = read_all(&csv(), "a,b\n\"1\n2\r\n3\r4\n\r5\",x\r\ny,z\n");
    assert_eq!(
        rows,
        [row(1, 2, &[text("1\n2\r\n3\r4\n\r5"), text("x")]), row(2, 8, &[text("y"), text("z")])]
    );
}

#[test]
fn a_byte_order_mark_is_ignored() {
    let (columns, rows) = read_all(&csv(), "\u{feff}\"a\",b\n1,\u{feff}2\n");
    assert_eq!(columns, ["a", "b"]);
    assert_eq!(rows, [row(1, 2, &[text("1"), text("\u{feff}2")])]);

    // Half a mark is not a mark, and no text either.
    for half in [&b"\xef"[..], b"\xef\xbb", b"\xef\xbb,b\n"] {
        let (columns, rows, broken) = read(&csv(), half);
        assert_eq!((columns.len(), rows.len()), (0, 0));
        assert_eq!(broken.unwrap().line, 1);
    }
}

#[test]
fn an_empty_file_has_no_columns() {
    for empty in ["", "\u{feff}", "\r\n\n"] {
        assert_eq!(read_all(&csv(), empty), (vec![], vec![]));
    }
}

#[test]
fn quotes_inside_a_plain_field_are_ordinary() {
    let (_, rows) = read_all(&csv(), "a\n5\" pipe");
    assert_eq!(rows, [row(1, 2, &[text("5\" pipe")])]);
}

#[test]
fn text_after_a_closing_quote_stops() {
    let (columns, rows, broken) = read(&csv(), b"a,b\n1,2\n\"x\"y,3");
    assert_eq!(columns, ["a", "b"]);
    assert_eq!(rows, [row(1, 2, &[text("1"), text("2")])]);
    let broken = broken.unwrap();
    assert_eq!(broken.line, 3);
    assert!(broken.message.contains("closing quote"), "{}", broken.message);
}

#[test]
fn an_open_quote_names_its_line() {
    let (_, rows, broken) = read(&csv(), b"a,b\n1,2\n3,\"4\n5,6\n");
    assert_eq!(rows, [row(1, 2, &[text("1"), text("2")])]);
    let broken = broken.unwrap();
    assert_eq!(broken.line, 3);
    assert!(broken.message.contains("never closed"), "{}", broken.message);

    // The row starts on line 2, the quote on line 3.
    let (_, _, broken) = read(&csv(), b"a,b\n\"1\n2\",\"3\n");
    assert_eq!(broken.unwrap().line, 3);
}

#[test]
fn a_row_has_a_limit() {
    let mut reader = Reader::new(&csv()).unwrap();
    assert_eq!(reader.push(b"a,b\n1,2\n3,\"").unwrap(), [row(1, 2, &[text("1"), text("2")])]);
    let part = "x\n".repeat(32 * 1024);
    let parts = 2 * MAX_ROW / part.len();
    let broken = (0..parts).map(|i| (i, reader.push(part.as_bytes()))).find(|(_, r)| r.is_err());
    let (read, broken) = broken.unwrap();
    assert_eq!(read, MAX_ROW / part.len() - 1);
    let broken = broken.unwrap_err();
    assert_eq!(broken.line, 3);
    assert!(broken.message.contains("16 MB"), "{}", broken.message);
    assert_eq!(reader.finish(), Err(broken));
}

#[test]
fn the_limit_of_a_row_is_exact_and_covers_unkept_values() {
    let read = |text: &str| {
        let whole = read_parts(&csv(), [text.as_bytes()]);
        assert!(whole == read_parts(&csv(), text.as_bytes().chunks(64 * 1024 - 1)));
        whole
    };
    let (_, rows, broken) = read(&format!("a\n{}\r\n1", "x".repeat(MAX_ROW)));
    assert_eq!((rows.len(), broken), (2, None));
    let (_, rows, broken) = read(&format!("a\n1\n{}\r\n1", "x".repeat(MAX_ROW + 1)));
    assert_eq!((rows.len(), broken.unwrap().line), (1, 3));
    let (_, rows, broken) = read(&format!("a\n1\n1,\"{}", "x".repeat(MAX_ROW)));
    assert_eq!((rows.len(), broken.unwrap().line), (1, 3));
}

#[test]
fn a_backslash_can_escape() {
    let format = Format::Csv(Csv { escape: Some('\\'), ..Csv::default() });
    let (_, rows) = read_all(&format, "a\n\"a\\\"b\\\\c\\d\"\n\\\"\n");
    // Outside quotes it is ordinary.
    assert_eq!(rows, [row(1, 2, &[text("a\"b\\c\\d")]), row(2, 3, &[text("\\\"")])]);

    let (_, _, broken) = read(&format, b"a\n\"b\\\"");
    assert_eq!(broken.unwrap().line, 2);
    let (_, _, broken) = read(&format, b"a\n\"b\"\"c\"");
    assert!(broken.unwrap().message.contains("closing quote"));

    let doubled = Format::Csv(Csv { escape: Some('"'), ..Csv::default() });
    assert_eq!(read_all(&doubled, "a\n\"b\"\"c\"").1, [row(1, 2, &[text("b\"c")])]);
}

#[test]
fn without_quotes_every_quote_is_ordinary() {
    let format = Format::Csv(Csv { quote: None, header: false, ..Csv::default() });
    let (_, rows) = read_all(&format, "\"a\",b");
    assert_eq!(rows, [row(1, 1, &[text("\"a\""), text("b")])]);
}

#[test]
fn null_has_a_text_of_its_own() {
    let format = Format::Csv(Csv { null_text: "NULL".into(), ..Csv::default() });
    let (columns, rows) = read_all(&format, "NULL,b,c\nNULL,\"NULL\",\n");
    assert_eq!(columns, ["NULL", "b", "c"]);
    assert_eq!(rows, [row(1, 2, &[Value::Null, text("NULL"), text("")])]);
}

#[test]
fn rows_of_the_wrong_length_are_invalid() {
    let (_, rows) = read_all(&csv(), "a,b\n1\n1,2,\"3\n\"\n1,2\n");
    assert_eq!(
        rows.iter().map(|r| (r.number, r.line)).collect::<Vec<_>>(),
        [(1, 2), (2, 3), (3, 5)]
    );
    assert_eq!(reason(&rows[0]), "The row has 1 value instead of 2.");
    assert_eq!(reason(&rows[1]), "The row has 3 values instead of 2.");
    assert_eq!(rows[2], row(3, 5, &[text("1"), text("2")]));
}

#[test]
fn empty_lines_are_rows_only_in_one_column() {
    let (_, rows) = read_all(&csv(), "a\n1\n\n2\n");
    assert_eq!(rows, [row(1, 2, &[text("1")]), row(2, 3, &[Value::Null]), row(3, 4, &[text("2")])]);
    let (columns, rows) = read_all(&csv(), "\r\n\na,b\n1,2\n\n3,4\n\n");
    assert_eq!(columns, ["a", "b"]);
    assert_eq!(rows, [row(1, 4, &[text("1"), text("2")]), row(2, 6, &[text("3"), text("4")])]);
}

#[test]
fn names_are_unique() {
    let (columns, _) = read_all(&csv(), " id ,,id,id_2,id\n");
    assert_eq!(columns, ["id", "column_2", "id_3", "id_2", "id_4"]);
    // A name in the file is worth more than one made up here.
    let (columns, _) = read_all(&csv(), ",column_1,column_1_2\n");
    assert_eq!(columns, ["column_1_3", "column_1", "column_1_2"]);
}

#[test]
fn without_a_header_columns_are_numbered() {
    let (columns, rows) = read_all(&without_header(), "a,b\n1,2\n");
    assert_eq!(columns, ["column_1", "column_2"]);
    assert_eq!(rows, [row(1, 1, &[text("a"), text("b")]), row(2, 2, &[text("1"), text("2")])]);
}

#[test]
fn columns_have_a_limit() {
    for format in [csv(), without_header()] {
        let (columns, rows, broken) = read(&format, "1,".repeat(MAX_COLUMNS).as_bytes());
        assert_eq!((columns.len(), rows.len()), (0, 0));
        let broken = broken.unwrap();
        assert_eq!(broken.line, 1);
        assert!(broken.message.contains("1600 columns"), "{}", broken.message);
        let most = format!("{}1\n", "1,".repeat(MAX_COLUMNS - 1));
        assert_eq!(read_parts(&format, [most.as_bytes()]).0.len(), MAX_COLUMNS);
    }
}

#[test]
fn a_zero_byte_makes_a_row_invalid() {
    let (_, rows) = read_all(&csv(), "a,b\n1,x\0y\n1,2\n");
    assert!(reason(&rows[0]).contains("Postgres cannot store"), "{}", reason(&rows[0]));
    assert!(reason(&rows[0]).contains("\"b\""), "{}", reason(&rows[0]));
    assert_eq!(rows[1], row(2, 3, &[text("1"), text("2")]));

    let (columns, _, broken) = read(&csv(), b"a\0,b\n1,2\n");
    assert_eq!((columns.len(), broken.unwrap().line), (0, 1));
}

#[test]
fn text_must_be_utf8() {
    let (_, rows, broken) = read(&csv(), b"a,b\n1,2\n3,\xff\n5,6\n");
    assert_eq!(rows, [row(1, 2, &[text("1"), text("2")])]);
    let broken = broken.unwrap();
    assert_eq!(broken.line, 3);
    assert!(broken.message.contains("UTF-8"), "{}", broken.message);
    // Two halves of an é in two fields are not an é.
    assert_eq!(read(&csv(), b"a,b\n\xc3,\xa9\n").2.unwrap().line, 2);
    assert_eq!(read_all(&csv(), "a\né🦀\n").1, [row(1, 2, &[text("é🦀")])]);
}

#[test]
fn options_must_not_contradict() {
    let error = |change: fn(&mut Csv)| {
        let mut options = Csv::default();
        change(&mut options);
        Reader::new(&Format::Csv(options)).err().unwrap()
    };
    assert_eq!(error(|o| o.delimiter = '"'), "The delimiter and the quote must differ.");
    assert_eq!(error(|o| o.delimiter = '\n'), "The delimiter cannot be a line break.");
    assert_eq!(error(|o| o.delimiter = 'é'), "The delimiter must be an ASCII character.");
    assert_eq!(error(|o| o.quote = Some('\r')), "The quote cannot be a line break.");
    assert_eq!(error(|o| o.escape = Some('é')), "The escape must be an ASCII character.");
    assert_eq!(error(|o| o.escape = Some(',')), "The delimiter and the escape must differ.");
    assert_eq!(
        error(|o| (o.quote, o.escape) = (None, Some('\\'))),
        "An escape works only inside quotes, so it needs a quote."
    );
    let null = "The NULL text can never match: it holds the delimiter or a line break, or starts with the quote.";
    assert_eq!(error(|o| o.null_text = "a,b".into()), null);
    assert_eq!(error(|o| o.null_text = "\n".into()), null);
    assert_eq!(error(|o| o.null_text = "\"\"".into()), null);
}

#[test]
fn options_have_defaults() {
    let format = |json| serde_json::from_value::<Format>(json).unwrap();
    let defaults =
        Csv { delimiter: ',', quote: Some('"'), escape: None, header: true, null_text: "".into() };
    assert_eq!(format(json!({"type": "csv"})), Format::Csv(defaults.clone()));
    assert_eq!(
        format(json!({"type": "csv", "quote": null, "nullText": "-"})),
        Format::Csv(Csv { quote: None, null_text: "-".into(), ..defaults })
    );
    assert_eq!(format(json!({"type": "json"})), Format::Json);
    assert_eq!(format(json!({"type": "jsonl"})), Format::Jsonl);
}

#[test]
fn a_delimiter_is_guessed() {
    let guess = |text: &str| guess_delimiter(text.as_bytes(), Some('"'));
    assert_eq!(guess("a;b;c"), ';');
    assert_eq!(guess("a\tb\n1,2,3\t4\n"), '\t');
    assert_eq!(guess("\"a,b\";c"), ';');
    assert_eq!(guess("one"), ',');
    assert_eq!(guess(""), ',');
    assert_eq!(guess("a|b"), '|');
    assert_eq!(guess("\"a\"\",,,\";c"), ';');
    assert_eq!(guess("5\" pipe;b"), ';');
    assert_eq!(guess("\u{feff}\r\n\"a,b\";c"), ';');
    assert_eq!(guess_delimiter(b"\"a,b\";c,d", None), ',');
}
