mod common;

use common::{
    TestDb,
    app::{App, Response, connected, form, hang_up, running, until},
    both,
};
use serde_json::{Value, json};
use std::time::Duration;

/// A condition: Rustgres has no connection to this database.
const NO_CONNECTION: &str = "NOT EXISTS (SELECT FROM pg_stat_activity
    WHERE datname = current_database() AND application_name = 'Rustgres')";

/// A table in which every row takes a second.
const SLOW: &str = "
    create table t(a int);
    create function slow() returns trigger language plpgsql
        as $$ begin perform pg_sleep(1); return new; end $$;
    create trigger slow before insert on t for each row execute function slow();";

fn request(table: &str, columns: &[&str]) -> Value {
    let mapped: Vec<Value> =
        columns.iter().map(|name| json!({ "from": name, "to": name })).collect();
    json!({ "schema": "public", "table": table, "format": { "type": "csv" },
        "columns": mapped, "seen": columns })
}

/// Begins an import, and returns the path of its routes.
async fn begin(app: &App, connection: &str, request: Value) -> String {
    let path = format!("/api/connections/{connection}/imports");
    let begun = app.post(&path, request).await.ok().json();
    format!("/api/imports/{}", begun["id"].as_str().unwrap())
}

async fn part(app: &App, import: &str, number: u64, text: &str) -> Response {
    app.put_bytes(&format!("{import}/chunks/{number}"), text.to_owned()).await
}

async fn finish(app: &App, import: &str) -> Response {
    app.post(&format!("{import}/finish"), json!(null)).await
}

async fn count(db: &TestDb) -> i64 {
    db.client().await.query_one("select count(*) from t", &[]).await.unwrap().get(0)
}

/// Checks how a request failed, and returns the whole answer.
#[track_caller]
fn failed(response: &Response, status: u16, code: &str) -> Value {
    let found = response.status.as_u16();
    assert_eq!(found, status, "{}", String::from_utf8_lossy(&response.body));
    let body = response.json();
    assert_eq!(body["error"]["code"], code, "{body}");
    body
}

#[tokio::test]
async fn a_file_is_imported_over_http() {
    both(|db| async move {
        let client = db.client().await;
        client.batch_execute("create table t(id int, name text)").await.unwrap();
        let (app, id) = connected(&db).await;
        let file = "id;name\n1;one\n2;\n3";
        let format = json!({ "type": "csv", "delimiter": ";" });
        let preview = json!({ "format": format, "text": file, "last": false });
        let path = format!("/api/connections/{id}/imports/preview");
        let preview = app.post(&path, preview).await.ok().json();
        let expected = json!({
            "columns": [{ "name": "id", "kind": "bigint" }, { "name": "name", "kind": "text" }],
            "rows": [
                { "row": 1, "line": 2, "values": ["1", "one"], "error": null },
                { "row": 2, "line": 3, "values": ["2", null], "error": null },
            ],
            "broken": null,
            "delimiter": ";",
        });
        assert_eq!(preview, expected);

        let mut wanted = request("t", &["id", "name"]);
        wanted["format"] = format;
        let begun = app.post(&format!("/api/connections/{id}/imports"), wanted).await.ok().json();
        let sql = "INSERT INTO \"public\".\"t\" (\"id\", \"name\")\n\
                   SELECT c1::integer, c2::text\nFROM pg_temp.rustgres_import";
        assert_eq!(begun["sql"], sql);
        let import = format!("/api/imports/{}", begun["id"].as_str().unwrap());
        assert_eq!(part(&app, &import, 0, file).await.ok().json(), json!({ "rows": 2 }));
        assert_eq!(part(&app, &import, 1, ";three\n").await.ok().json(), json!({ "rows": 3 }));
        assert_eq!(count(&db).await, 0);
        let done = finish(&app, &import).await.ok().json();
        assert_eq!(done, json!({ "read": 3, "inserted": 3, "unexpected": [] }));
        assert_eq!(count(&db).await, 3);

        // It cannot be undone any more, however often one asks.
        for _ in 0..2 {
            failed(&app.delete(&import).await, 409, "already_imported");
        }
        assert_eq!(finish(&app, &import).await.ok().json(), done);
        assert_eq!(count(&db).await, 3);
        until(&client, NO_CONNECTION).await;
    })
    .await;
}

#[tokio::test]
async fn a_preview_shows_a_hundred_rows() {
    both(|db| async move {
        let (app, id) = connected(&db).await;
        let preview = async |format: Value, text: &str, last: bool| {
            let body = json!({ "format": format, "text": text, "last": last });
            app.post(&format!("/api/connections/{id}/imports/preview"), body).await
        };
        let csv = json!({ "type": "csv" });
        // Nothing after the last row that is shown is mentioned.
        let file = "{\"a\":1}\n".repeat(98) + "[]\n{\"b\":[1, 2]}\n{\"c\":1}\n";
        let shown = preview(json!({ "type": "jsonl" }), &file, true).await.ok().json();
        let columns = json!([{ "name": "a", "kind": "bigint" }, { "name": "b", "kind": "jsonb" }]);
        assert_eq!((&shown["columns"], &shown["delimiter"]), (&columns, &json!(null)));
        let rows = shown["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 100);
        // A row that came before a name has no value for it.
        assert_eq!(rows[0]["values"], json!(["1", null]));
        assert_eq!(rows[98]["error"], "The line holds JSON, but not an object.");
        assert_eq!(rows[98]["values"], json!(null));
        assert_eq!(rows[99]["values"], json!([null, "[1, 2]"]));

        let file = "a,b\n1,2\n3,\"4";
        let shown = preview(csv.clone(), file, false).await.ok().json();
        assert_eq!((shown["rows"].as_array().unwrap().len(), &shown["broken"]), (1, &json!(null)));
        let shown = preview(csv.clone(), file, true).await.ok().json();
        assert_eq!(shown["broken"]["line"], 3);
        let shown = preview(csv, "a;b;c\n", true).await.ok().json();
        assert_eq!((&shown["delimiter"], &shown["rows"]), (&json!(";"), &json!([])));
        assert_eq!(shown["columns"][0]["name"], "a;b;c");
        let wrong = preview(json!({ "type": "csv", "delimiter": "é" }), "a", true).await;
        failed(&wrong, 400, "invalid");
        let path = "/api/connections/gone/imports/preview";
        let body = json!({ "format": { "type": "json" }, "text": "[]", "last": true });
        failed(&app.post(path, body).await, 404, "not_found");
    })
    .await;
}

#[tokio::test]
async fn parts_must_come_in_order() {
    both(|db| async move {
        db.client().await.batch_execute("create table t(a int)").await.unwrap();
        let (app, id) = connected(&db).await;
        let import = begin(&app, &id, request("t", &["a"])).await;
        let part = async |number, text| part(&app, &import, number, text).await;
        assert_eq!(failed(&part(1, "a\n").await, 409, "out_of_order")["expected"], 0);
        part(0, "a\n1\n").await.ok();
        assert_eq!(failed(&part(0, "a\n1\n").await, 409, "out_of_order")["expected"], 1);
        assert_eq!(failed(&part(2, "3\n").await, 409, "out_of_order")["expected"], 1);
        // The same part twice at once is read once.
        let (one, two) = tokio::join!(part(1, "2\n"), part(1, "2\n"));
        let mut statuses = [one.status.as_u16(), two.status.as_u16()];
        statuses.sort_unstable();
        assert_eq!(statuses, [200, 409]);
        assert_eq!(finish(&app, &import).await.ok().json()["inserted"], 2);
        assert_eq!(count(&db).await, 2);
    })
    .await;
}

#[tokio::test]
async fn cancelling_undoes_everything() {
    both(|db| async move {
        let client = db.client().await;
        client.batch_execute(SLOW).await.unwrap();
        // This one is slow while the transaction is being committed.
        let later = "create table later(a int);
                     create constraint trigger slow after insert on later
                     deferrable initially deferred for each row execute function slow()";
        client.batch_execute(later).await.unwrap();
        let (app, id) = connected(&db).await;
        let file = format!("a\n{}", "1\n".repeat(60));
        for (table, statement) in [("t", "INSERT INTO"), ("later", "COMMIT")] {
            let import = begin(&app, &id, request(table, &["a"])).await;
            part(&app, &import, 0, &file).await.ok();
            let (finished, cancelled) = tokio::join!(finish(&app, &import), async {
                until(&client, &running(statement)).await;
                app.delete(&import).await
            });
            assert_eq!(cancelled.status, 204, "{table}");
            let error = failed(&finished, 422, "postgres");
            assert_eq!(error["error"]["pg"]["kind"], "cancelled");
            until(&client, NO_CONNECTION).await;
            failed(&finish(&app, &import).await, 410, "import_ended");
            let sql = format!("select count(*) from {table}");
            assert_eq!(client.query_one(&sql, &[]).await.unwrap().get::<_, i64>(0), 0);
        }

        // Between two parts nothing runs that could be stopped.
        let import = begin(&app, &id, request("t", &["a"])).await;
        part(&app, &import, 0, "a\n1\n").await.ok();
        assert_eq!(app.delete(&import).await.status, 204);
        failed(&part(&app, &import, 1, "2\n").await, 410, "import_ended");
        until(&client, NO_CONNECTION).await;
        assert_eq!(count(&db).await, 0);
    })
    .await;
}

#[tokio::test]
async fn an_idle_import_is_undone() {
    both(|db| async move {
        let client = db.client().await;
        client.batch_execute(SLOW).await.unwrap();
        let app = App::with_import_limit(Duration::from_millis(800)).login().await;
        let saved = app.post("/api/connections", form(&db)).await.ok().json();
        let id = saved["id"].as_str().unwrap();
        let import = begin(&app, id, request("t", &["a"])).await;
        // Each part starts the time again.
        part(&app, &import, 0, "a\n").await.ok();
        for number in 1..4 {
            tokio::time::sleep(Duration::from_millis(400)).await;
            part(&app, &import, number, "1\n").await.ok();
        }
        // Writing takes three seconds, and that is not idle.
        finish(&app, &import).await.ok();
        assert_eq!(count(&db).await, 3);

        let import = begin(&app, id, request("t", &["a"])).await;
        part(&app, &import, 0, "a\n1\n").await.ok();
        until(&client, NO_CONNECTION).await;
        let error = failed(&finish(&app, &import).await, 410, "import_ended");
        assert_eq!(error["error"]["message"], "This import has ended and cannot go on.");
        failed(&app.delete(&import).await, 410, "import_ended");
        assert_eq!(count(&db).await, 3);
    })
    .await;
}

#[tokio::test]
async fn an_import_finishes_when_the_browser_leaves() {
    both(|db| async move {
        let client = db.client().await;
        client.batch_execute(SLOW).await.unwrap();
        let (app, id) = connected(&db).await;
        let import = begin(&app, &id, request("t", &["a"])).await;
        part(&app, &import, 0, "a\n1\n2\n").await.ok();
        let request = format!("POST {import}/finish");
        hang_up(&app, (&request, json!(null)), &client, &running("INSERT INTO")).await;
        until(&client, "(SELECT count(*) = 2 FROM t)").await;
        until(&client, NO_CONNECTION).await;
        assert_eq!(finish(&app, &import).await.ok().json()["inserted"], 2);
    })
    .await;
}

#[tokio::test]
async fn a_failed_import_leaves_no_connection() {
    both(|db| async move {
        let client = db.client().await;
        client.batch_execute("create table t(a int)").await.unwrap();
        let (app, id) = connected(&db).await;
        let import = begin(&app, &id, request("t", &["a"])).await;
        let broken = part(&app, &import, 0, "a\n1\n\"2\"x\n").await;
        let message = "There is text between a closing quote and the next delimiter.";
        let error = failed(&broken, 422, "broken_file");
        assert_eq!(error["error"]["message"], format!("Line 3: {message}"));
        assert_eq!(error["broken"], json!({ "line": 3, "message": message }));
        until(&client, NO_CONNECTION).await;
        failed(&finish(&app, &import).await, 410, "import_ended");

        let import = begin(&app, &id, request("t", &["a"])).await;
        part(&app, &import, 0, "a\nx\n").await.ok();
        let error = failed(&finish(&app, &import).await, 422, "invalid_rows");
        let problem = json!({ "row": 1, "line": 2, "column": "a",
            "message": "invalid input syntax for type integer: \"x\"" });
        assert_eq!(error["problems"], json!({ "rows": 1, "first": [problem] }));
        let message = "1 row is invalid, so nothing was imported.";
        assert_eq!(error["error"]["message"], message);
        until(&client, NO_CONNECTION).await;
        assert_eq!(app.delete(&import).await.status, 204);
        assert_eq!(count(&db).await, 0);

        // A part that is too large never reaches the import, which can go on.
        let import = begin(&app, &id, request("t", &["a"])).await;
        let large = "\n".repeat(8 * 1024 * 1024 + 1);
        assert_eq!(part(&app, &import, 0, &large).await.status, 413);
        part(&app, &import, 0, "a\n1\n").await.ok();
        assert_eq!(finish(&app, &import).await.ok().json()["inserted"], 1);
    })
    .await;
}

#[tokio::test]
async fn a_role_without_temporary_tables_is_told() {
    both(|db| async move {
        let client = db.client().await;
        let (name, role) = (&db.config.database, format!("r_{}", db.config.database));
        let setup = format!(
            "create table t(a int); create role {role} login password 'test';
             grant insert on t to {role}; revoke temporary on database {name} from public"
        );
        client.batch_execute(&setup).await.unwrap();
        let app = App::new().login().await;
        let mut limited = form(&db);
        limited["user"] = json!(role);
        let saved = app.post("/api/connections", limited).await.ok().json();
        let path = format!("/api/connections/{}/imports", saved["id"].as_str().unwrap());
        let error = failed(&app.post(&path, request("t", &["a"])).await, 422, "postgres");
        let message = "This role may not create temporary tables, which an import needs. Ask for \
                       the TEMPORARY privilege on the database.";
        assert_eq!(error["error"]["message"], message);
        until(&client, NO_CONNECTION).await;
        client.batch_execute(&format!("drop owned by {role}; drop role {role}")).await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn imports_need_a_login() {
    let app = App::new();
    for path in ["/api/connections/env/imports/preview", "/api/connections/env/imports"] {
        assert_eq!(app.post(path, json!({})).await.status, 401);
    }
    assert_eq!(part(&app, "/api/imports/x", 0, "a").await.status, 401);
    assert_eq!(finish(&app, "/api/imports/x").await.status, 401);
    assert_eq!(app.delete("/api/imports/x").await.status, 401);
    // The same requests exist for people who have logged in.
    let app = app.login().await;
    failed(&part(&app, "/api/imports/x", 0, "a").await, 410, "import_ended");
    failed(&finish(&app, "/api/imports/x").await, 410, "import_ended");
    failed(&app.delete("/api/imports/x").await, 410, "import_ended");
}
