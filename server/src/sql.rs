//! Splits SQL scripts and classifies statements without parsing them fully.

mod mask;
mod risk;

pub use mask::mask_secrets;
pub use risk::{Risk, risk};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Returns rows that a cursor can page through.
    Cursor,
    Direct,
    Begin,
    End {
        chain: bool,
    },
    Rollback {
        chain: bool,
    },
    RollbackTo,
    /// `COPY` over the client connection, which Rustgres does not support.
    CopyStdio,
}

/// `start` and `end` are UTF-16 offsets into the script, as browsers count them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Statement {
    pub text: String,
    pub start: usize,
    pub end: usize,
    pub kind: Kind,
}

#[derive(Debug, PartialEq)]
enum Token {
    /// An unquoted word, in lower case.
    Word(String),
    Symbol(char),
    /// A literal, quoted name or number.
    Other,
}

struct Scanner<'a> {
    text: &'a str,
    at: usize,
}

impl Scanner<'_> {
    fn rest(&self) -> &str {
        &self.text[self.at..]
    }

    fn take_while(&mut self, accept: impl Fn(char) -> bool) {
        let rest = self.rest();
        self.at += rest.find(|c| !accept(c)).unwrap_or(rest.len());
    }

    /// Moves past the next `end`, or to the end of the text when there is none.
    fn skip_past(&mut self, end: &str) {
        let rest = self.rest();
        self.at += rest.find(end).map_or(rest.len(), |i| i + end.len());
    }

    fn quoted(&mut self, quote: char, backslash: bool) {
        self.at += 1;
        while let Some(c) = self.rest().chars().next() {
            self.at += c.len_utf8();
            if backslash && c == '\\' {
                self.at += self.rest().chars().next().map_or(0, char::len_utf8);
            } else if c == quote {
                if !self.rest().starts_with(quote) {
                    return;
                }
                self.at += 1;
            }
        }
    }

    fn block_comment(&mut self) {
        let mut depth = 0;
        while !self.rest().is_empty() {
            if self.rest().starts_with("/*") {
                depth += 1;
                self.at += 2;
            } else if self.rest().starts_with("*/") {
                depth -= 1;
                self.at += 2;
                if depth == 0 {
                    return;
                }
            } else {
                self.at += self.rest().chars().next().map_or(0, char::len_utf8);
            }
        }
    }

    /// The `$tag$` at the current position, if there is one.
    fn dollar_tag(&self) -> Option<String> {
        let rest = &self.rest()[1..];
        let end = rest.find(|c: char| !is_word(c) || c == '$')?;
        let starts_with_digit = rest.starts_with(|c: char| c.is_ascii_digit());
        (rest[end..].starts_with('$') && !starts_with_digit).then(|| format!("${}$", &rest[..end]))
    }
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '$' || !c.is_ascii()
}

/// Yields each token with its start and end, skipping spaces and comments.
impl Iterator for Scanner<'_> {
    type Item = (Token, usize, usize);

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            self.take_while(char::is_whitespace);
            if self.rest().starts_with("--") {
                self.skip_past("\n");
            } else if self.rest().starts_with("/*") {
                self.block_comment();
            } else {
                break;
            }
        }
        let start = self.at;
        let c = self.rest().chars().next()?;
        let token = match c {
            '\'' | '"' => {
                self.quoted(c, false);
                Token::Other
            }
            '$' => match self.dollar_tag() {
                Some(tag) => {
                    self.at += tag.len();
                    self.skip_past(&tag);
                    Token::Other
                }
                None => {
                    self.at += 1;
                    Token::Symbol('$')
                }
            },
            _ if c.is_ascii_digit() => {
                self.take_while(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.');
                Token::Other
            }
            _ if is_word(c) => {
                self.take_while(is_word);
                let word = self.text[start..self.at].to_lowercase();
                if word == "e" && self.rest().starts_with('\'') {
                    self.quoted('\'', true);
                    Token::Other
                } else {
                    Token::Word(word)
                }
            }
            _ => {
                self.at += c.len_utf8();
                Token::Symbol(c)
            }
        };
        Some((token, start, self.at))
    }
}

pub fn split(script: &str) -> Vec<Statement> {
    let mut statements = Vec::new();
    let mut utf16 = Utf16 { text: script, byte: 0, units: 0 };
    let mut begin = 0;
    let mut words: Vec<String> = Vec::new(); // words outside parentheses
    let mut empty = true;
    let mut parens = 0usize;
    let mut blocks = 0usize; // open blocks inside a BEGIN ATOMIC body

    let mut finish = |from: usize, to: usize, words: &[String]| {
        let raw = &script[from..to];
        let from = from + (raw.len() - raw.trim_start().len());
        let text = raw.trim();
        let start = utf16.advance(from);
        let end = utf16.advance(from + text.len());
        statements.push(Statement { text: text.to_owned(), start, end, kind: classify(words) });
    };

    for (token, start, end) in (Scanner { text: script, at: 0 }) {
        match token {
            Token::Symbol(';') if parens == 0 && blocks == 0 => {
                if !empty {
                    finish(begin, start, &words);
                }
                begin = end;
                words.clear();
                empty = true;
                continue;
            }
            Token::Symbol('(') => parens += 1,
            Token::Symbol(')') => parens = parens.saturating_sub(1),
            Token::Word(word) => {
                if blocks > 0 {
                    match word.as_str() {
                        "case" | "begin" => blocks += 1,
                        "end" => blocks -= 1,
                        _ => {}
                    }
                } else if word == "atomic"
                    && words.first().is_some_and(|w| w == "create")
                    && words.last().is_some_and(|w| w == "begin")
                {
                    blocks = 1;
                }
                // The first word counts even inside parentheses: `(select 1)`.
                if parens == 0 || words.is_empty() {
                    words.push(word);
                }
            }
            _ => {}
        }
        empty = false;
    }
    if !empty {
        finish(begin, script.len(), &words);
    }
    statements
}

/// Converts increasing byte offsets to UTF-16 offsets in one pass.
struct Utf16<'a> {
    text: &'a str,
    byte: usize,
    units: usize,
}

impl Utf16<'_> {
    fn advance(&mut self, to: usize) -> usize {
        self.units += self.text[self.byte..to].encode_utf16().count();
        self.byte = to;
        self.units
    }
}

fn classify(words: &[String]) -> Kind {
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let has = |word: &str| words.contains(&word);
    let pair = |a: &str, b: &str| words.windows(2).any(|w| w == [a, b]);
    let chain = pair("and", "chain");
    match words.as_slice() {
        ["select" | "values" | "table", ..] if !has("into") => Kind::Cursor,
        ["with", ..] if !["insert", "update", "delete", "merge", "into"].into_iter().any(has) => {
            Kind::Cursor
        }
        ["begin", ..] | ["start", "transaction", ..] => Kind::Begin,
        ["commit" | "rollback", "prepared", ..] => Kind::Direct,
        ["commit" | "end", ..] => Kind::End { chain },
        ["prepare", "transaction", ..] => Kind::End { chain: false },
        ["rollback" | "abort", "to", ..] | ["rollback", _, "to", ..] => Kind::RollbackTo,
        ["rollback" | "abort", ..] => Kind::Rollback { chain },
        ["copy", ..] if pair("from", "stdin") || pair("to", "stdout") => Kind::CopyStdio,
        _ => Kind::Direct,
    }
}

pub fn is_ddl(text: &str) -> bool {
    let first = Scanner { text, at: 0 }.next();
    matches!(first, Some((Token::Word(word), ..))
        if ["create", "alter", "drop", "comment", "import"].contains(&word.as_str()))
}

/// Whether a statement may have to wait until no other transaction uses a table.
pub fn needs_table_alone(text: &str) -> bool {
    let words = first_words(text, 5);
    match words.first().map(String::as_str) {
        Some("create") => words.iter().any(|word| word == "replace" || word == "concurrently"),
        Some(first) => [
            "alter", "drop", "truncate", "vacuum", "cluster", "lock", "reindex", "refresh", "do",
            "call",
        ]
        .contains(&first),
        None => false,
    }
}

/// Whether a query locks the rows it returns, as with `FOR UPDATE`.
pub fn locks_rows(text: &str) -> bool {
    let mut after_for = false;
    (Scanner { text, at: 0 }).any(|(token, ..)| {
        let Token::Word(word) = token else {
            after_for = false;
            return false;
        };
        let found = after_for && matches!(word.as_str(), "update" | "share" | "no" | "key");
        after_for = word == "for";
        found
    })
}

/// Whether Postgres refuses to run a statement inside a transaction.
pub fn refuses_transaction(text: &str) -> bool {
    let words = first_words(text, 5);
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["vacuum" | "cluster", ..]
        | ["alter", "system", ..]
        | ["discard", "all", ..]
        | ["commit" | "rollback", "prepared", ..]
        | ["create" | "drop", "database" | "tablespace" | "subscription", ..]
        | ["reindex", "database" | "system" | "schema", ..] => true,
        ["create" | "drop" | "reindex", ..] => words.contains(&"concurrently"),
        _ => false,
    }
}

/// The first unquoted words of a statement, in lower case.
pub fn first_words(text: &str, count: usize) -> Vec<String> {
    let words = Scanner { text, at: 0 }.map_while(|(token, ..)| match token {
        Token::Word(word) => Some(word),
        _ => None,
    });
    words.take(count).collect()
}

/// Names followed directly by a bracket, as `EXPLAIN` writes function calls.
pub fn called_functions(line: &str) -> Vec<String> {
    let name_before = |(at, _): (usize, &str)| {
        let before = &line[..at];
        if let Some(quoted) = before.strip_suffix('"') {
            // A quote inside a name is doubled.
            let mut start = quoted.len();
            loop {
                start = quoted[..start].rfind('"')?;
                match quoted[..start].strip_suffix('"') {
                    Some(rest) => start = rest.len(),
                    None => return Some(quoted[start + 1..].replace("\"\"", "\"")),
                }
            }
        }
        let part = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
        let name = &before[before.trim_end_matches(part).len()..];
        (!name.is_empty()).then(|| name.to_owned())
    };
    line.match_indices('(').filter_map(name_before).collect()
}

/// Maps a position reported by Postgres (1-based, in characters) to a script offset.
pub fn utf16_offset(statement: &Statement, char_position: u32) -> usize {
    let before = (char_position as usize).saturating_sub(1);
    statement.start + statement.text.chars().take(before).map(char::len_utf16).sum::<usize>()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(s: &str) -> Vec<String> {
        split(s).into_iter().map(|x| x.text).collect()
    }

    #[test]
    fn splits_only_on_real_semicolons() {
        assert_eq!(texts("select ';'; select 2"), ["select ';'", "select 2"]);
        assert_eq!(texts(r#"select 1 as "a;b"; select 2"#).len(), 2);
        assert_eq!(texts(r"select E'\';'; select 2").len(), 2);
        assert_eq!(texts(r"select '\'; select 2").len(), 2);
        assert_eq!(texts("select 'it''s;'; select 2").len(), 2);
        assert_eq!(texts("select $x$ ; $$ ; $x$; select 2").len(), 2);
        assert_eq!(texts("select 1 /* ; /* ; */ ; */; select 2").len(), 2);
        assert_eq!(texts("select 1 -- ;\n; -- only a comment\n;"), ["select 1 -- ;"]);
        assert_eq!(texts("select a$1$b, 1; select 2").len(), 2);
        assert_eq!(texts("select $1; select 2").len(), 2);
        assert_eq!(
            texts("create rule r as on insert to t do (select 1; select 2); select 3").len(),
            2
        );
    }

    #[test]
    fn keeps_begin_atomic_bodies_whole() {
        let f = "create function f() returns int begin atomic select 1; \
                 select case when true then 2 end; end";
        assert_eq!(texts(&format!("{f}; select 3")), [f, "select 3"]);
        assert_eq!(texts("begin; select 1; end").len(), 3);
    }

    #[test]
    fn classifies() {
        let end = |chain| Kind::End { chain };
        for (sql, kind) in [
            ("select 1", Kind::Cursor),
            ("/* c */ (select 1)", Kind::Cursor),
            ("SELECT 1", Kind::Cursor),
            ("values (1)", Kind::Cursor),
            ("table t", Kind::Cursor),
            ("with a as (select 1) select * from a", Kind::Cursor),
            ("with a as (select 1) insert into t select * from a", Kind::Direct),
            ("with a as (select 1) delete from t", Kind::Direct),
            ("with a as (insert into t values (1) returning b) select * from a", Kind::Cursor),
            ("select 1 into t", Kind::Direct),
            ("select (select 1 as \"into\")", Kind::Cursor),
            ("vacuum", Kind::Direct),
            ("update t set a = 1", Kind::Direct),
            ("begin", Kind::Begin),
            ("start transaction", Kind::Begin),
            ("commit", end(false)),
            ("end", end(false)),
            ("prepare transaction 'x'", end(false)),
            ("commit prepared 'x'", Kind::Direct),
            ("commit and chain", end(true)),
            ("commit and no chain", end(false)),
            ("abort", Kind::Rollback { chain: false }),
            ("rollback and chain", Kind::Rollback { chain: true }),
            ("rollback to savepoint a", Kind::RollbackTo),
            ("rollback work to a", Kind::RollbackTo),
            ("copy t from stdin", Kind::CopyStdio),
            ("copy (select 1) to stdout", Kind::CopyStdio),
            ("copy t from '/tmp/x'", Kind::Direct),
        ] {
            assert_eq!(split(sql)[0].kind, kind, "{sql}");
        }
    }

    #[test]
    fn offsets_are_utf16() {
        let script = "select '😀'; select é x";
        let s = &split(script)[1];
        assert_eq!((s.start, s.end), (13, 23));
        assert_eq!(utf16_offset(s, 8), 20);
        let s = &split("select '😀é', nope")[0];
        assert_eq!(utf16_offset(s, 14), 14);
        assert_eq!(utf16_offset(s, 999), s.end);
    }

    #[test]
    fn unfinished_input_is_one_statement() {
        for sql in [
            "select 'a; select 2",
            "select \"a; b",
            "select $$a; b",
            "select /* a; b",
            "select E'\\",
        ] {
            assert_eq!(split(sql).len(), 1, "{sql}");
        }
        assert!(split("").is_empty());
        assert!(split(" ;; \n").is_empty());
    }

    #[test]
    fn finds_called_functions() {
        let line = r#"  Output: random(), s."Odd ""f"((a.b)::text), (1 + lower(x)), "a"("y"(1))"#;
        assert_eq!(called_functions(line), ["random", "Odd \"f", "lower", "a", "y"]);
        assert!(called_functions("  Filter: (a > (1))").is_empty());
        assert!(called_functions("").is_empty());
    }

    #[test]
    fn knows_what_cannot_run_in_a_transaction() {
        for sql in [
            "VACUUM t",
            "create unique index concurrently i on t (a)",
            "drop index concurrently if exists i",
            "reindex table concurrently t",
            "create database d",
            "alter system set a = 1",
        ] {
            assert!(refuses_transaction(sql), "{sql}");
        }
        for sql in ["create index i on t (a)", "select 1", "drop table t", "reindex table t"] {
            assert!(!refuses_transaction(sql), "{sql}");
        }
    }

    #[test]
    fn recognises_ddl() {
        assert!(is_ddl("-- x\nCREATE table t()"));
        assert!(is_ddl("drop table t"));
        assert!(!is_ddl("select 'create'"));
        assert!(!is_ddl(""));
    }

    #[test]
    fn masks_passwords_and_nothing_else() {
        for (sql, masked) in [
            ("alter role a password 'x''y' login", "alter role a password '***' login"),
            ("ALTER USER a ENCRYPTED PASSWORD E'x\\'y'", "ALTER USER a ENCRYPTED PASSWORD '***'"),
            ("alter role a password $x$pw$x$", "alter role a password '***'"),
            ("alter role a password null", "alter role a password null"),
            ("options (user 'u', password 'p')", "options (user 'u', password '***')"),
            (
                "update t set \"password\" = 'p', b = 'c'",
                "update t set \"password\" = '***', b = 'c'",
            ),
            ("select 1 where password = other", "select 1 where password = other"),
            ("select dblink('host=h password=p q')", "select dblink('host=h password=*** q')"),
            ("connection 'password=''a b'' x=1'", "connection 'password=''***'' x=1'"),
            ("select 'postgres://u:p@h/d'", "select 'postgres://u:***@h/d'"),
            ("-- postgres://u:p@h/d\nselect 1", "-- postgres://u:***@h/d\nselect 1"),
            (
                "do $$ begin alter role é password 'p'; end $$",
                "do $$ begin alter role é password '***'; end $$",
            ),
            ("execute 'alter role a password ''p'''", "execute 'alter role a password ''***'''"),
            ("select 'the password is wrong'", "select 'the password is wrong'"),
            ("select 'http://h/a:b@c'", "select 'http://h/a:b@c'"),
            (
                "insert into t values ('{\"password\": \"p\", \"a\": \"b\"}')",
                "insert into t values ('{\"password\": \"***\", \"a\": \"b\"}')",
            ),
            (
                "select 'Your password''s old. Isn''t it'",
                "select 'Your password''s old. Isn''t it'",
            ),
            ("select '\"password\", \"x\"'", "select '\"password\", \"x\"'"),
            (
                "-- alter role a password 'p'\nselect 1 /* password=p */",
                "-- alter role a password '***'\nselect 1 /* password=*** */",
            ),
            ("alter role a password U&'p' login", "alter role a password U&'***' login"),
        ] {
            assert_eq!(mask_secrets(sql).0, masked);
        }
        assert_eq!(mask_secrets("alter role a password 'p'").1, ["p"]);
        assert!(mask_secrets("select 1").1.is_empty());
    }

    #[test]
    fn finds_risky_statements() {
        for (sql, expected) in [
            ("drop table t", Some(Risk::Drop)),
            ("/* x */ DROP SCHEMA s cascade", Some(Risk::Drop)),
            ("alter table t drop column c", Some(Risk::Drop)),
            ("alter table t drop c", Some(Risk::Drop)),
            ("alter table t alter c drop not null", None),
            ("alter table t alter c drop default", None),
            ("alter table t drop constraint c", None),
            ("truncate t", Some(Risk::Truncate)),
            ("delete from t", Some(Risk::Delete)),
            ("delete from t where a = 1", None),
            ("delete from t using (select 1 where true) x", Some(Risk::Delete)),
            ("update t set a = 1", Some(Risk::Update)),
            ("update t set a = (select 1 where true)", Some(Risk::Update)),
            ("update t set a = 1 where b", None),
            ("with x as (select 1) delete from t", Some(Risk::Delete)),
            ("with x as (delete from t returning *) select * from x", Some(Risk::Delete)),
            ("explain analyze delete from t", Some(Risk::Delete)),
            ("explain (analyze) delete from t", Some(Risk::Delete)),
            ("explain delete from t", None),
            ("select * from t for update", None),
            ("with x as (select 1) select * from t for no key update", None),
            ("insert into t values (1) on conflict (a) do update set a = 2", None),
            ("create function f() returns void begin atomic delete from t; end", None),
            ("select 'drop table t'", None),
            ("select \"delete\" from t", None),
        ] {
            assert_eq!(risk(sql), expected, "{sql}");
        }
    }
}
