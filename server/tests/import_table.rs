mod common;

use common::{
    TestDb,
    app::{running, until},
    both,
};
use rustgres::pg::{
    event::PgFail,
    import::{Import, ImportFail, Outcome, Problem, Problems, Progress, Request, Unexpected},
};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use tokio_postgres::Client;

/// A request for a table in `public`. Each pair names a column of the file and one of the table.
fn request(format: &str, table: &str, columns: &[(&str, &str)]) -> Value {
    let mapped = columns.iter().map(|(from, to)| json!({ "from": from, "to": to }));
    json!({
        "schema": "public",
        "table": table,
        "format": { "type": format },
        "columns": mapped.collect::<Vec<_>>(),
        "seen": columns.iter().map(|(from, _)| from).collect::<Vec<_>>(),
    })
}

/// A request that leaves every name as it is.
fn same(format: &str, table: &str, columns: &[&str]) -> Value {
    request(format, table, &columns.iter().map(|name| (*name, *name)).collect::<Vec<_>>())
}

async fn begin(db: &TestDb, request: Value) -> Result<Import, ImportFail> {
    Import::begin(&db.config, serde_json::from_value::<Request>(request).unwrap()).await
}

/// Imports a file that arrives in one part.
async fn import(db: &TestDb, request: Value, file: &str) -> Result<Outcome, ImportFail> {
    let import = begin(db, request).await?;
    import.part(0, file.as_bytes()).await?;
    import.finish().await
}

/// Why something was refused.
#[track_caller]
fn refused<T>(result: Result<T, ImportFail>) -> String {
    match result {
        Err(ImportFail::Refused(message)) => message,
        Err(other) => panic!("another failure: {other:?}"),
        Ok(_) => panic!("it was not refused"),
    }
}

/// A condition: Rustgres has no connection to this database.
const NO_CONNECTION: &str = "NOT EXISTS (SELECT FROM pg_stat_activity
    WHERE datname = current_database() AND application_name = 'Rustgres')";

/// Everything that a query returns, as Postgres writes it.
async fn texts(client: &Client, sql: &str) -> Vec<String> {
    let sql = format!("SELECT coalesce(q::text, 'NULL') FROM ({sql}) q");
    client.query(&sql, &[]).await.unwrap().iter().map(|row| row.get(0)).collect()
}

fn outcome(read: u64) -> Outcome {
    Outcome { read, inserted: read, unexpected: Vec::new() }
}

#[tokio::test]
async fn a_csv_file_is_appended() {
    both(|db| async move {
        let client = db.client().await;
        client
            .batch_execute("create table t(id int, name text); insert into t values (1, 'old')")
            .await
            .unwrap();
        let import = begin(&db, same("csv", "t", &["id", "name"])).await.unwrap();
        let parts = ["id,name\n2,on", "e\n3,\"t", "wo\"\n4,three"];
        let read = [0, 1, 2];
        for (number, (part, rows)) in (0..).zip(parts.into_iter().zip(read)) {
            let progress = import.part(number, part.as_bytes()).await.unwrap();
            assert_eq!(progress, Progress { rows });
        }
        assert_eq!(texts(&client, "select * from t").await, ["(1,old)"]);
        assert_eq!(import.finish().await.unwrap(), outcome(3));
        let rows = texts(&client, "select * from t order by id").await;
        assert_eq!(rows, ["(1,old)", "(2,one)", "(3,two)", "(4,three)"]);
        // Asking again tells the same, and adds nothing.
        assert_eq!(import.finish().await.unwrap(), outcome(3));
        assert!(matches!(import.part(3, b"5,x\n").await, Err(ImportFail::Ended)));
        assert_eq!(texts(&client, "select count(*) from t").await, ["(4)"]);
    })
    .await;
}

#[tokio::test]
async fn texts_arrive_unchanged() {
    both(|db| async move {
        let client = db.client().await;
        client.batch_execute("create table t(n serial, v text)").await.unwrap();
        let values = [
            Some("a\tb"),
            Some("a\nb"),
            Some("a\r\nb\rc"),
            Some("\\"),
            Some("\\N"),
            Some("\\."),
            Some("x\n\\.\ny"),
            Some("\\t\\n\\x41\\101"),
            Some("say \"hi\", 'you'"),
            Some("🦀 é \u{feff}"),
            Some(" spaces "),
            Some("NULL"),
            Some(""),
            None,
        ];
        let csv = values.map(|value| match value {
            Some(text) => format!("\"{}\"\n", text.replace('"', "\"\"")),
            None => "\n".to_owned(),
        });
        let json = values.map(|value| json!({ "v": value }));
        let files = [
            ("csv", format!("v\n{}", csv.concat())),
            ("json", json!(json).to_string()),
            ("jsonl", json.map(|row| format!("{row}\n")).concat()),
        ];
        for (format, file) in files {
            import(&db, same(format, "t", &["v"]), &file).await.unwrap();
            let rows = client.query("select v from t order by n", &[]).await.unwrap();
            let found: Vec<Option<&str>> = rows.iter().map(|row| row.get(0)).collect();
            assert_eq!(found, values, "{format}");
            client.batch_execute("truncate t").await.unwrap();
        }
    })
    .await;
}

#[tokio::test]
async fn every_kind_of_type() {
    both(|db| async move {
        let client = db.client().await;
        let columns = [
            ("ints", "int4[]", r#"{1,NULL,3}"#),
            ("grid", "text[][]", r#"{{"a b","c,d"},{"e\"f\\",NULL}}"#),
            ("doc", "jsonb", r#"{"a": [1, "x"]}"#),
            ("raw", "json", r#"{"b" :  1, "b": 2}"#),
            ("mood", "mood", "very happy"),
            ("small", "small", "5"),
            ("bytes", "bytea", r"\xdeadbeef"),
            ("span", "int4range", "[1,5)"),
            ("price", "numeric(20,5)", "123456789012345.12345"),
            ("at", "timestamptz(3)", "2026-01-02 03:04:05.678+00"),
            ("id", "uuid", "a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11"),
            ("ip", "inet", "10.0.0.1/8"),
            ("bits", "bit(3)", "101"),
            ("pause", "interval", "1 day 02:03:04"),
            ("spot", "spot", r#"(1,"a b")"#),
            ("spots", "spot[]", r#"{"(1,\"a b\")",NULL}"#),
            ("shade", "other.\"Shade\"", "dark, blue"),
            ("letters", "varchar(3)[]", "{abc,NULL}"),
            ("code", "char(3)", "ab"),
            ("initial", "\"char\"", "x"),
            ("label", "name", "a label"),
            ("boxes", "box[]", "{(1,1),(0,0);(3,3),(2,2)}"),
        ];
        let definitions = columns.map(|(name, kind, _)| format!("\"{name}\" {kind}")).join(", ");
        let literals = columns.map(|(.., v)| format!("'{}'", v.replace('\'', "''"))).join(", ");
        client
            .batch_execute(&format!(
                "create type mood as enum ('sad', 'very happy');
                 create domain small as int check (value < 10);
                 create type spot as (x int, label text);
                 create schema other; create type other.\"Shade\" as enum ('dark, blue');
                 create table t({definitions}); create table expected({definitions});
                 set standard_conforming_strings = on;
                 insert into expected values ({literals}), ({})",
                columns.map(|_| "NULL").join(", ")
            ))
            .await
            .unwrap();
        let names = columns.map(|(name, ..)| name);
        let quoted = |value: &str| format!("\"{}\"", value.replace('"', "\"\""));
        let csv = format!(
            "{}\n{}\n{}\n",
            names.join(","),
            columns.map(|(.., value)| quoted(value)).join(","),
            ",".repeat(columns.len() - 1)
        );
        // Objects are written as such, and everything else as a text.
        let members = columns.map(|(name, kind, value)| match kind {
            "json" | "jsonb" => format!("\"{name}\": {value}"),
            _ => format!("\"{name}\": {}", json!(value)),
        });
        let jsonl = format!("{{{}}}\n{{}}\n", members.join(", "));
        let expected = texts(&client, "select * from expected").await;
        for (format, file) in [("csv", csv), ("jsonl", jsonl)] {
            let result = import(&db, same(format, "t", &names), &file).await.unwrap();
            assert_eq!(result, outcome(2), "{format}");
            assert_eq!(texts(&client, "select * from t").await, expected, "{format}");
            client.batch_execute("truncate t").await.unwrap();
        }
    })
    .await;
}

#[tokio::test]
async fn lists_become_arrays() {
    both(|db| async move {
        let client = db.client().await;
        let columns = [
            ("ints", "int[]", "[1,null]", "{1,NULL}"),
            (
                "words",
                "text[]",
                r#"["a\"b","c\\d","NULL",""," e,}"]"#,
                r#"{"a\"b","c\\d","NULL",""," e,}"}"#,
            ),
            ("grid", "int[]", "[[1,2],[3,4]]", "{{1,2},{3,4}}"),
            (
                "docs",
                "jsonb[]",
                r#"[{"a":1},[2],"3",4,null]"#,
                r#"{"{\"a\":1}","[2]","\"3\"","4",NULL}"#,
            ),
            ("raws", "json[]", r#"[[1, 2]]"#, r#"{"[1, 2]"}"#),
            ("flags", "bool[]", "[true,false]", "{t,f}"),
            ("none", "text[]", "[]", "{}"),
            ("mixed", "text[]", r#"[1,true,{"a":1}]"#, r#"{1,true,"{\"a\":1}"}"#),
            ("listed", "listed", "[1,2]", "{1,2}"),
            ("boxes", "box[]", r#"["(1,1),(0,0)","(3,3),(2,2)"]"#, "{(1,1),(0,0);(3,3),(2,2)}"),
            // Elsewhere a list keeps its text.
            ("doc", "jsonb", "[1,[2]]", "[1,[2]]"),
            ("plain", "text", "[1, 2]", "[1, 2]"),
        ];
        let definitions = columns.map(|(name, kind, ..)| format!("{name} {kind}")).join(", ");
        let literals = columns.map(|(.., value)| format!("'{value}'")).join(", ");
        client
            .batch_execute(&format!(
                "create domain listed as int[];
                 create table t({definitions}); create table expected({definitions});
                 insert into expected values ({literals})"
            ))
            .await
            .unwrap();
        let members = columns.map(|(name, _, list, _)| format!("\"{name}\": {list}")).join(", ");
        let names = columns.map(|(name, ..)| name);
        import(&db, same("json", "t", &names), &format!("[{{{members}}}]")).await.unwrap();
        let expected = texts(&client, "select * from expected").await;
        assert_eq!(texts(&client, "select * from t").await, expected);
    })
    .await;
}

/// `"1"` in a JSON file is a text, also for a column that could hold the number.
#[tokio::test]
async fn a_json_text_stays_a_text_in_a_json_column() {
    both(|db| async move {
        let client = db.client().await;
        client
            .batch_execute(
                "create domain document as jsonb; create table t(a jsonb, b json, c document)",
            )
            .await
            .unwrap();
        let file = r#"{"a": "1", "b": "say \"hi\"", "c": "x"}"#;
        import(&db, same("jsonl", "t", &["a", "b", "c"]), file).await.unwrap();
        let kinds =
            "select jsonb_typeof(a), a #>> '{}', json_typeof(b), b #>> '{}', c #>> '{}' from t";
        let expected = [r#"(string,1,string,"say ""hi""",x)"#];
        assert_eq!(texts(&client, kinds).await, expected);
        // In a CSV file the same text is the JSON itself.
        import(&db, same("csv", "t", &["a"]), "a\n1\n").await.unwrap();
        let kinds = "select jsonb_typeof(a) from t where b is null";
        assert_eq!(texts(&client, kinds).await, ["(number)"]);
    })
    .await;
}

#[tokio::test]
async fn columns_that_are_left_out_get_their_default() {
    both(|db| async move {
        let client = db.client().await;
        client
            .batch_execute(
                "create table t(id serial primary key, n int, pad text, made date default '2026-01-01')",
            )
            .await
            .unwrap();
        // Rows of very different sizes, so that some leave gaps in the pages of a table.
        let line = |n: usize| format!("{n},{}\n", "x".repeat(n * 7919 % 3000));
        let lines: Vec<String> = (1..=2000).map(line).collect();
        let import = begin(&db, same("csv", "t", &["n", "pad"])).await.unwrap();
        import.part(0, b"n,pad\n").await.unwrap();
        for (number, part) in (1..).zip(lines.chunks(100)) {
            import.part(number, part.concat().as_bytes()).await.unwrap();
        }
        assert_eq!(import.finish().await.unwrap(), outcome(2000));
        let sql = "select count(*) from t where id = n and made = '2026-01-01' and length(pad) = n * 7919 % 3000";
        assert_eq!(texts(&client, sql).await, ["(2000)"]);
    })
    .await;
}

#[tokio::test]
async fn unexpected_names_are_reported() {
    both(|db| async move {
        let client = db.client().await;
        client.batch_execute("create table t(a int)").await.unwrap();
        let mut wanted = same("jsonl", "t", &["a"]);
        wanted["seen"] = json!(["a", "left out"]);
        let import = begin(&db, wanted).await.unwrap();
        import.part(0, b"{\"a\":1,\"left out\":1}\n{\"a\":2,\"new\":1}\n").await.unwrap();
        import.part(1, b"{\"new\":null,\"a\":3}\n{\"late\":[],\"new\":\"\"}\n").await.unwrap();
        let unexpected = |name: &str, rows| Unexpected { name: name.into(), rows };
        let outcome = import.finish().await.unwrap();
        assert_eq!(outcome.unexpected, [unexpected("new", 2), unexpected("late", 1)]);
        assert_eq!((outcome.read, outcome.inserted), (4, 4));
        assert_eq!(texts(&client, "select * from t").await, ["(1)", "(2)", "(3)", "()"]);
    })
    .await;
}

#[tokio::test]
async fn the_shown_sql_is_exact() {
    both(|db| async move {
        let client = db.client().await;
        client
            .batch_execute(
                "create schema \"My \"\"S\"; create type \"My \"\"S\".\"Kind\" as enum ('a');
                 create table \"My \"\"S\".\"Order's\"(\"select\" \"My \"\"S\".\"Kind\", \"A\"\"b\" varchar(9))",
            )
            .await
            .unwrap();
        let mut wanted = request("csv", "Order's", &[("x", "A\"b"), ("y", "select")]);
        wanted["schema"] = json!("My \"S");
        let import = begin(&db, wanted).await.unwrap();
        assert_eq!(
            import.sql(),
            "INSERT INTO \"My \"\"S\".\"Order's\" (\"A\"\"b\", \"select\")\n\
             SELECT c1::character varying(9), c2::\"My \"\"S\".\"Kind\"\n\
             FROM pg_temp.rustgres_import"
        );
        import.part(0, b"y,x\na,b\n").await.unwrap();
        import.finish().await.unwrap();
        let rows = texts(&client, "select * from \"My \"\"S\".\"Order's\"").await;
        assert_eq!(rows, ["(a,b)"]);
    })
    .await;
}

#[tokio::test]
async fn what_cannot_be_a_target_is_refused() {
    both(|db| async move {
        let client = db.client().await;
        client
            .batch_execute(
                "create table t(a int, g int generated always as (a) stored,
                                i int generated always as identity);
                 create view v as select a from t;
                 create materialized view m as select a from t;
                 create foreign data wrapper w; create server s foreign data wrapper w;
                 create foreign table f(a int) server s",
            )
            .await
            .unwrap();
        let why = async |request: Value| refused(begin(&db, request).await);
        assert_eq!(why(same("csv", "v", &["a"])).await, "Rows cannot be imported into a view.");
        let message = "Rows cannot be imported into a materialized view.";
        assert_eq!(why(same("csv", "m", &["a"])).await, message);
        let message = "Rows cannot be imported into a foreign table.";
        assert_eq!(why(same("csv", "f", &["a"])).await, message);
        assert_eq!(why(same("csv", "t", &["g"])).await, "Postgres sets the column g itself.");
        assert_eq!(why(same("csv", "t", &["i"])).await, "Postgres sets the column i itself.");
        assert_eq!(why(same("csv", "t", &["x"])).await, "The table has no column x.");
        let twice = request("csv", "t", &[("a", "a"), ("b", "a")]);
        assert_eq!(why(twice).await, "The column a of the table was chosen twice.");
        let twice = request("csv", "t", &[("a", "a"), ("a", "g")]);
        assert_eq!(why(twice).await, "The column a of the file was chosen twice.");
        assert_eq!(why(same("csv", "t", &[])).await, "Choose at least one column.");
        let mut quotes = same("csv", "t", &["a"]);
        quotes["format"]["delimiter"] = json!("\"");
        assert_eq!(why(quotes).await, "The delimiter and the quote must differ.");
        assert_eq!(why(same("csv", "none", &["a"])).await, "The table public.none was not found.");

        let mut read_only = db.clone();
        read_only.config.read_only = true;
        let message = refused(begin(&read_only, same("csv", "t", &["a"])).await);
        assert_eq!(message, "This connection is read-only.");
        until(&client, NO_CONNECTION).await;
    })
    .await;
}

#[tokio::test]
async fn a_role_that_may_not_insert_is_told_at_once() {
    both(|db| async move {
        let client = db.client().await;
        let role = format!("r_{}", db.config.database);
        let setup = format!(
            "create table t(a int, b int); create role {role} login password 'test';
             grant select, insert (a) on t to {role}"
        );
        client.batch_execute(&setup).await.unwrap();
        let mut limited = db.clone();
        limited.config.user = role.clone();
        let message = refused(begin(&limited, same("csv", "t", &["a", "b"])).await);
        assert_eq!(message, "This role may not insert into the column b.");
        assert_eq!(import(&limited, same("csv", "t", &["a"]), "a\n1\n").await.unwrap(), outcome(1));
        client.batch_execute(&format!("drop owned by {role}; drop role {role}")).await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn time_limits_of_the_server_do_not_end_an_import() {
    both(|db| async move {
        let client = db.client().await;
        let set =
            |name: &str| format!("alter database {} set {name} = '300ms';", db.config.database);
        let mut setup = "create table t(a int);
             create function slow() returns trigger language plpgsql
                 as $$ begin perform pg_sleep(0.5); return new; end $$;
             create trigger slow before insert on t for each row execute function slow();"
            .to_owned();
        setup += &set("statement_timeout");
        setup += &set("idle_in_transaction_session_timeout");
        if db.version > 16 {
            setup += &set("transaction_timeout");
        }
        client.batch_execute(&setup).await.unwrap();
        let import = begin(&db, same("csv", "t", &["a"])).await.unwrap();
        tokio::time::sleep(Duration::from_millis(600)).await;
        import.part(0, b"a\n1\n").await.unwrap();
        assert_eq!(import.finish().await.unwrap(), outcome(1));
    })
    .await;
}

#[tokio::test]
async fn a_file_with_nothing_but_names_adds_nothing() {
    both(|db| async move {
        let client = db.client().await;
        client.batch_execute("create table t(a int, b int)").await.unwrap();
        for file in ["a,b\n", "a,b"] {
            let result = import(&db, same("csv", "t", &["a", "b"]), file).await;
            assert_eq!(result.unwrap(), outcome(0));
        }
    })
    .await;
}

#[tokio::test]
async fn a_missing_file_column_is_an_error() {
    both(|db| async move {
        let client = db.client().await;
        client.batch_execute("create table t(a int, b int)").await.unwrap();
        let message = "The file has no column \"b\".";
        // The first line of a CSV file already tells.
        let csv = begin(&db, same("csv", "t", &["a", "b"])).await.unwrap();
        assert_eq!(refused(csv.part(0, b"a,c\n1,2\n").await), message);
        assert!(matches!(csv.finish().await, Err(ImportFail::Ended)));
        let json = begin(&db, same("json", "t", &["a", "b"])).await.unwrap();
        json.part(0, b"[{\"a\":1}]").await.unwrap();
        assert_eq!(refused(json.finish().await), message);
        assert_eq!(texts(&client, "select * from t").await, Vec::<String>::new());
    })
    .await;
}

/// What was wrong with the values of a file.
#[track_caller]
fn invalid(result: Result<Outcome, ImportFail>) -> Problems {
    match result {
        Err(ImportFail::Invalid(problems)) => problems,
        other => panic!("not a list of problems: {other:?}"),
    }
}

/// Each problem as row, line, column and message.
fn listed(problems: &Problems) -> Vec<(u64, u64, &str, &str)> {
    fn list(p: &Problem) -> (u64, u64, &str, &str) {
        (p.row, p.line, p.column.as_deref().unwrap_or("-"), p.message.as_str())
    }
    problems.first.iter().map(list).collect()
}

/// A domain that raises an error for the value 13, instead of only refusing it.
const RAISING: &str = "
    create function not_13(n int) returns bool language plpgsql
        as $$ begin if n = 13 then raise 'unlucky'; end if; return true; end $$;
    create domain lucky as int check (not_13(value));";

/// The type of a column `n`, and a last line that makes Postgres 19 give up the quick way.
const SLOW_WAY: [(&str, &str); 2] = [("int", ""), ("lucky", ",13\n")];

#[tokio::test]
async fn invalid_values_are_listed_and_nothing_is_written() {
    both(|db| async move {
        let client = db.client().await;
        client
            .batch_execute(
                "create table t(\"N\" int, day date, grid int[], doc jsonb, note text);
                 insert into t values (1)",
            )
            .await
            .unwrap();
        let wanted = request(
            "csv",
            "t",
            &[("day", "day"), ("n", "N"), ("grid", "grid"), ("doc", "doc"), ("note", "note")],
        );
        let file = "n,day,grid,doc,note\n\
                    1,2026-01-01,{1},{},\"two\nlines\"\n\
                    x,2026-02-30,{1},{},\n\
                    ,,,,\n\
                    2,2026-01-01,{y},{a},\n\
                    99999999999,2026-01-01,,,z\n";
        let import = begin(&db, wanted).await.unwrap();
        let (start, end) = file.split_at(60);
        import.part(0, start.as_bytes()).await.unwrap();
        assert_eq!(import.part(1, end.as_bytes()).await.unwrap().rows, 5);
        let problems = invalid(import.finish().await);
        assert_eq!(problems.rows, 3);
        let expected = [
            (2, 4, "n", "invalid input syntax for type integer: \"x\""),
            (2, 4, "day", "date/time field value out of range: \"2026-02-30\""),
            (4, 6, "grid", "invalid input syntax for type integer: \"y\""),
            (4, 6, "doc", "invalid input syntax for type json"),
            (5, 7, "n", "value \"99999999999\" is out of range for type integer"),
        ];
        assert_eq!(listed(&problems), expected);
        assert!(matches!(import.finish().await, Err(ImportFail::Ended)));
        assert!(matches!(import.part(2, b"").await, Err(ImportFail::Ended)));
        assert_eq!(texts(&client, "select \"N\" from t").await, ["(1)"]);
    })
    .await;
}

#[tokio::test]
async fn long_texts_are_not_cut() {
    both(|db| async move {
        let client = db.client().await;
        client.batch_execute(RAISING).await.unwrap();
        let too_long = "value too long for type character varying(3)";
        let long_name = "n".repeat(64);
        let cases = [
            ("varchar(3)", "abc", "abcd", too_long),
            ("char(3)", "abc", "abcd", "value too long for type character(3)"),
            ("short", "abc", "abcd", too_long),
            ("bit(3)", "101", "1011", "bit string length 4 does not match type bit(3)"),
            ("varbit(3)", "101", "1011", "bit string too long for type bit varying(3)"),
            ("varchar(3)[]", "{abc}", "{abc,abcd}", too_long),
            // Postgres itself would shorten these without an error.
            ("varchar(3)", "ab ", "abc ", too_long),
            ("short", "ab ", "abc ", "value too long for type public.short"),
            ("name", &long_name[1..], &long_name, "value too long for type name"),
            ("\"char\"", "a", "ab", "value too long for type \"char\""),
        ];
        client.batch_execute("create domain short as varchar(3)").await.unwrap();
        for (kind, fits, long, message) in cases {
            // The value 13 makes Postgres 19 check the slow way too.
            for (extra, last) in SLOW_WAY {
                let create = format!("drop table if exists t; create table t(v {kind}, n {extra})");
                client.batch_execute(&create).await.unwrap();
                let columns = ["v", "n"];
                let file = format!("v,n\n\"{fits}\",1\n\"{long}\",2\n,3\n\"{fits}\",\n{last}");
                let problems = invalid(import(&db, same("csv", "t", &columns), &file).await);
                let mut expected = vec![(2, 3, "v", message)];
                expected.extend((!last.is_empty()).then_some((5, 6, "n", "unlucky")));
                assert_eq!(listed(&problems), expected, "{kind} {long}");
                let file = format!("v,n\n\"{fits}\",1\n");
                import(&db, same("csv", "t", &columns), &file).await.unwrap();
                let found = client.query("select v::text from t", &[]).await.unwrap();
                assert_eq!(found[0].get::<_, &str>(0), fits, "{kind}");
            }
        }
    })
    .await;
}

#[tokio::test]
async fn rows_of_the_wrong_length_are_listed_too() {
    both(|db| async move {
        let client = db.client().await;
        client.batch_execute("create table t(a int, b int[])").await.unwrap();
        let wanted = same("csv", "t", &["a", "b"]);
        let file = "a,b\n1\nx,\n1,{}\n1,{},3\n2,y\n";
        let problems = invalid(import(&db, wanted, file).await);
        assert_eq!(problems.rows, 4);
        let expected = [
            (1, 2, "-", "The row has 1 value instead of 2."),
            (2, 3, "a", "invalid input syntax for type integer: \"x\""),
            (4, 5, "-", "The row has 3 values instead of 2."),
            (5, 6, "b", "malformed array literal: \"y\""),
        ];
        assert_eq!(listed(&problems), expected);

        // A mistake that is found before Postgres sees the value names its column.
        let file = "{\"a\":\"x\"}\n{\"b\":[\"\\u0000\"]}\n[]\n{\"b\":[[1],[2,3]]}\n";
        let problems = invalid(import(&db, same("jsonl", "t", &["a", "b"]), file).await);
        let columns: Vec<_> = problems.first.iter().map(|p| (p.row, p.column.as_deref())).collect();
        assert_eq!(columns, [(1, Some("a")), (2, Some("b")), (3, None), (4, Some("b"))]);
        let message = "The value of \"b\" holds a zero character, which Postgres cannot store.";
        assert_eq!(problems.first[1].message, message);

        // Not one line of this file has names.
        let problems = invalid(import(&db, same("jsonl", "t", &["a"]), "1\n").await);
        assert_eq!(problems.rows, 1);
        assert_eq!(texts(&client, "select * from t").await, Vec::<String>::new());
    })
    .await;
}

#[tokio::test]
async fn a_long_list_ends_after_a_thousand() {
    both(|db| async move {
        let client = db.client().await;
        client.batch_execute(RAISING).await.unwrap();
        client.batch_execute("create table t(a int, b int, c lucky)").await.unwrap();
        // Of each three rows, the first is too short and the second has two mistakes.
        let line = |n: usize| ["1\n", "x,y,1\n", "1,1,1\n"][n % 3];
        // The last one makes Postgres 19 check the slow way when `c` is chosen.
        let file = format!("a,b,c\n{}1,1,13\n", (0..2250).map(line).collect::<String>());
        for c in [None, Some("c")] {
            let columns: Vec<&str> = ["a", "b"].into_iter().chain(c).collect();
            let problems = invalid(import(&db, same("csv", "t", &columns), &file).await);
            let rows = 1500 + u64::from(c.is_some());
            assert_eq!((problems.rows, problems.first.len()), (rows, 1000));
            let expected = (0..2250).flat_map(|n| {
                let columns: &[&str] = [&["-"][..], &["a", "b"], &[]][n as usize % 3];
                columns.iter().map(move |column| (n + 1, n + 2, *column))
            });
            let found =
                listed(&problems).into_iter().map(|(row, line, column, _)| (row, line, column));
            assert!(found.eq(expected.take(1000)));
        }

        // Postgres repeats the whole value in this message.
        let long = "é".repeat(100_000);
        let problems =
            invalid(import(&db, same("csv", "t", &["a"]), &format!("a\n{long}\n")).await);
        let message = &problems.first[0].message;
        assert!(message.starts_with("invalid input syntax for type integer: \"éé"), "{message}");
        assert!(message.ends_with("é…") && message.len() < 510, "{}", message.len());
    })
    .await;
}

#[tokio::test]
async fn types_that_raise_errors_are_checked_the_slow_way() {
    both(|db| async move {
        let client = db.client().await;
        client.batch_execute(RAISING).await.unwrap();
        client
            .batch_execute(
                "create domain wanted as text not null check (value <> '');
                 create table t(n lucky, w wanted, at timestamptz(0), \"it's \"\"x\"\"\" int4range)",
            )
            .await
            .unwrap();
        if db.version >= 16 {
            let sql = "select pg_input_is_valid('13', 'lucky')";
            assert!(client.query(sql, &[]).await.is_err(), "the quick way works");
        }
        let names = ["n", "w", "at", "it's \"x\""];
        let file = |rows: &str| format!("n,w,at,\"it's \"\"x\"\"\"\n{rows}");
        let rows = "1,a,2026-01-01 00:00:00+00,\"[1,2)\"\n\
                    13,b,,\"[2,1)\"\n\
                    x,\"\",,\n";
        let problems = invalid(import(&db, same("csv", "t", &names), &file(rows)).await);
        let expected = [
            (2, 3, "n", "unlucky"),
            (
                2,
                3,
                names[3],
                "range lower bound must be less than or equal to range upper bound",
            ),
            (3, 4, "n", "invalid input syntax for type integer: \"x\""),
            (3, 4, "w", "value for domain wanted violates check constraint \"wanted_check\""),
        ];
        assert_eq!(listed(&problems), expected);
        let good = file("1,a,2026-01-01 00:00:00+00,\"[1,2)\"\n");
        assert_eq!(import(&db, same("csv", "t", &names), &good).await.unwrap(), outcome(1));
        assert_eq!(texts(&client, "select n, w from t").await, ["(1,a)"]);
    })
    .await;
}

/// A variable of a composite type cannot be given a text, so these are checked in another way.
#[tokio::test]
async fn composites_are_checked() {
    both(|db| async move {
        let client = db.client().await;
        client.batch_execute(RAISING).await.unwrap();
        client
            .batch_execute(
                "create type spot as (x int, label varchar(3));
                 create domain near as spot check ((value).x < 10);
                 create domain nearer as near check ((value).x < 5)",
            )
            .await
            .unwrap();
        let wrong = |domain: &str, check: &str| {
            format!("value for domain {domain} violates check constraint \"{check}\"")
        };
        let too_long = "value too long for type character varying(3)".to_owned();
        let integer = "invalid input syntax for type integer: \"x\"".to_owned();
        let malformed = "malformed record literal: \"1\"".to_owned();
        let common = [("(1,abcd)", too_long), ("(x,abc)", integer), ("1", malformed)];
        let cases = [
            ("spot", vec![]),
            ("near", vec![("(10,abc)", wrong("near", "near_check"))]),
            (
                "nearer",
                vec![
                    ("(10,abc)", wrong("nearer", "near_check")),
                    ("(5,abc)", wrong("nearer", "nearer_check")),
                ],
            ),
        ];
        for (kind, more) in cases {
            // The value 13 makes Postgres 19 check the slow way too.
            for (extra, last) in SLOW_WAY {
                let create = format!("drop table if exists t; create table t(v {kind}, n {extra})");
                client.batch_execute(&create).await.unwrap();
                let bad: Vec<_> = common.iter().chain(&more).collect();
                let lines = bad.iter().map(|(value, _)| format!("\"{value}\",1\n"));
                // The first row is valid.
                let file = format!("v,n\n\"(,)\",1\n{}{last}", lines.collect::<String>());
                let problems = invalid(import(&db, same("csv", "t", &["v", "n"]), &file).await);
                let mut expected: Vec<_> = (2..)
                    .zip(&bad)
                    .map(|(row, (_, message))| (row, row + 1, "v", message.as_str()))
                    .collect();
                let row = bad.len() as u64 + 2;
                expected.extend((!last.is_empty()).then_some((row, row + 1, "n", "unlucky")));
                assert_eq!(listed(&problems), expected, "{kind} {extra}");
                assert_eq!(problems.rows, expected.len() as u64);

                let file = "v,n\n\"(,)\",1\n\"(1,)\",1\n\"(,abc)\",1\n,1\n";
                let done = import(&db, same("csv", "t", &["v", "n"]), file).await.unwrap();
                assert_eq!(done, outcome(4), "{kind} {extra}");
                let found = texts(&client, "select v::text from t").await;
                assert_eq!(found, ["(\"(,)\")", "(\"(1,)\")", "(\"(,abc)\")", "()"]);
            }
        }
    })
    .await;
}

#[tokio::test]
async fn a_constraint_undoes_everything() {
    both(|db| async move {
        let client = db.client().await;
        client
            .batch_execute(
                "create table parent(id int primary key); insert into parent values (1);
                 create table u(id int unique); insert into u values (3);
                 create table f(id int references parent);
                 create table n(id int not null);
                 create table d(id int references parent deferrable initially deferred)",
            )
            .await
            .unwrap();
        let fail = async |table: &str| -> PgFail {
            let file = "id\n1\n2\n3\n\n";
            match import(&db, same("csv", table, &["id"]), file).await {
                Err(ImportFail::Pg(fail)) => fail,
                other => panic!("no error of Postgres: {other:?}"),
            }
        };
        let expected = [
            (
                "u",
                "duplicate key value violates unique constraint \"u_id_key\"",
                "Key (id)=(3) already exists.",
                "(3)",
            ),
            (
                "f",
                "insert or update on table \"f\" violates foreign key constraint \"f_id_fkey\"",
                "Key (id)=(2) is not present in table \"parent\".",
                "",
            ),
            (
                "n",
                "null value in column \"id\" of relation \"n\" violates not-null constraint",
                "Failing row contains (null).",
                "",
            ),
            (
                "d",
                "insert or update on table \"d\" violates foreign key constraint \"d_id_fkey\"",
                "Key (id)=(2) is not present in table \"parent\".",
                "",
            ),
        ];
        for (table, message, detail, rows) in expected {
            let fail = fail(table).await;
            assert_eq!((fail.message.as_str(), fail.detail.as_deref()), (message, Some(detail)));
            assert_eq!(texts(&client, &format!("select * from {table}")).await.concat(), rows);
        }
    })
    .await;
}

/// A request can be dropped at any moment. Then the reader and the temporary table may not agree
/// any more, so nothing of it may ever be saved.
#[tokio::test]
async fn work_that_is_dropped_halfway_ends_the_import() {
    both(|db| async move {
        let client = db.client().await;
        client
            .batch_execute(
                "create table t(a text);
                 create function slow() returns trigger language plpgsql
                     as $$ begin perform pg_sleep(1); return new; end $$;
                 create trigger slow before insert on t for each row execute function slow()",
            )
            .await
            .unwrap();
        let file = format!("a\n{}", format!("{}\n", "x".repeat(99)).repeat(80_000));
        let part = begin(&db, same("csv", "t", &["a"])).await.unwrap();
        let soon = Duration::from_millis(1);
        let dropped = tokio::time::timeout(soon, part.part(0, file.as_bytes())).await;
        assert!(dropped.is_err(), "the part was too quick");
        assert!(matches!(part.part(0, b"a\n").await, Err(ImportFail::Ended)));

        let finish = begin(&db, same("csv", "t", &["a"])).await.unwrap();
        finish.part(0, b"a\n1\n2\n").await.unwrap();
        let writing = running("INSERT INTO");
        tokio::select! {
            _ = finish.finish() => panic!("it was too quick"),
            () = until(&client, &writing) => {}
        }
        assert!(matches!(finish.finish().await, Err(ImportFail::Ended)));
        assert!(part.cancel().await && finish.cancel().await);
        until(&client, NO_CONNECTION).await;
        assert_eq!(texts(&client, "select count(*) from t").await, ["(0)"]);
    })
    .await;
}

#[tokio::test]
async fn cancel_says_what_happened_at_any_moment() {
    both(|db| async move {
        let client = db.client().await;
        client
            .batch_execute(
                "create table parent(id int primary key); insert into parent values (1);
                 create table t(a int references parent deferrable initially deferred)",
            )
            .await
            .unwrap();
        let file = format!("a\n{}", "1\n".repeat(2000));
        let (mut undone, mut saved) = (0, 0);
        // The delays reach from the start of an undisturbed import to well after its end.
        let mut usual = Duration::ZERO;
        for round in 0..=30 {
            let import = begin(&db, same("csv", "t", &["a"])).await.unwrap();
            import.part(0, file.as_bytes()).await.unwrap();
            if round == 0 {
                let started = Instant::now();
                import.finish().await.unwrap();
                usual = started.elapsed();
                client.batch_execute("truncate t").await.unwrap();
                continue;
            }
            let (finished, cancelled) = tokio::join!(import.finish(), async {
                tokio::time::sleep(usual * 3 * (round - 1) / 30).await;
                import.cancel().await
            });
            assert_eq!(finished.is_err(), cancelled, "round {round}: {finished:?}");
            let rows = client.query_one("select count(*) from t", &[]).await.unwrap();
            assert_eq!(rows.get::<_, i64>(0), if cancelled { 0 } else { 2000 }, "round {round}");
            client.batch_execute("truncate t").await.unwrap();
            *if cancelled { &mut undone } else { &mut saved } += 1;
        }
        assert!(undone > 0 && saved > 0, "{undone} undone, {saved} saved");
    })
    .await;
}

/// The answer to `COMMIT` can get lost, and then nobody may claim to know how it ended.
#[tokio::test]
async fn a_connection_lost_while_saving_is_not_called_undone() {
    both(|db| async move {
        let client = db.client().await;
        client
            .batch_execute(
                "create table t(a int);
                 create function slow() returns trigger language plpgsql
                     as $$ begin perform pg_sleep(60); return new; end $$;
                 create constraint trigger slow after insert on t deferrable initially deferred
                     for each row execute function slow()",
            )
            .await
            .unwrap();
        let import = begin(&db, same("csv", "t", &["a"])).await.unwrap();
        import.part(0, b"a\n1\n").await.unwrap();
        let (finished, ()) = tokio::join!(import.finish(), async {
            until(&client, &running("COMMIT")).await;
            let end = "select pg_terminate_backend(pid) from pg_stat_activity
                       where datname = current_database() and application_name = 'Rustgres'";
            client.batch_execute(end).await.unwrap();
        });
        let Err(ImportFail::Pg(fail)) = finished else { panic!("{finished:?}") };
        let start = "The connection was lost while Postgres was saving the rows, so they may be \
                     in the table or not.";
        assert!(fail.message.starts_with(start), "{}", fail.message);
        assert!(!import.cancel().await);
        assert!(matches!(import.finish().await, Err(ImportFail::Ended)));

        // Before that moment it is certain that nothing was written.
        let import = begin(&db, same("csv", "t", &["a"])).await.unwrap();
        client
            .batch_execute(
                "select pg_terminate_backend(pid) from pg_stat_activity
                 where datname = current_database() and application_name = 'Rustgres'",
            )
            .await
            .unwrap();
        assert!(matches!(import.part(0, b"a\n1\n").await, Err(ImportFail::Pg(_))));
        assert!(import.cancel().await);
    })
    .await;
}
