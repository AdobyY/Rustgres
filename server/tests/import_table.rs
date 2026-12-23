mod common;

use common::{TestDb, both};
use rustgres::pg::import::{Import, ImportFail, Outcome, Progress, Request, Unexpected};
use serde_json::{Value, json};
use std::time::Duration;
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
        let connections = "select count(*) from pg_stat_activity
                           where datname = current_database() and application_name = 'Rustgres'";
        for _ in 0..100 {
            if texts(&client, connections).await == ["(0)"] {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("a refused import left a connection open");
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
