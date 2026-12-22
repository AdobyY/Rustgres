mod common;

use common::{TestDb, app::App, both};
use futures_util::StreamExt;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

fn form(db: &TestDb) -> Value {
    let c = &db.config;
    json!({
        "name": "shop", "host": c.host, "port": c.port, "database": c.database, "user": c.user,
        "password": c.password, "sslMode": "disable", "caCert": null, "readOnly": false,
        "color": "green",
    })
}

/// A logged-in app with one saved connection, and its id.
async fn connected(db: &TestDb) -> (App, String) {
    let app = App::new().login().await;
    let id =
        app.post("/api/connections", form(db)).await.ok().json()["id"].as_str().unwrap().into();
    (app, id)
}

async fn run(app: &App, tab: &str, connection: &str, script: &str) -> common::Output {
    let body = json!({ "connectionId": connection, "script": script });
    app.post(&format!("/api/tabs/{tab}/run"), body).await.ok().lines()
}

#[tokio::test]
async fn connections_are_managed_without_revealing_passwords() {
    both(|db| async move {
        let (app, id) = connected(&db).await;
        let list = app.get("/api/connections").await.ok();
        assert!(!String::from_utf8_lossy(&list.body).contains("\"password\""));
        let saved = &list.json()[0];
        assert_eq!((&saved["name"], &saved["hasPassword"]), (&json!("shop"), &json!(true)));

        let mut change = form(&db);
        change["name"] = json!("renamed");
        change["password"] = json!(null);
        app.put(&format!("/api/connections/{id}"), change).await.ok();
        assert_eq!(app.get("/api/connections").await.json()[0]["name"], "renamed");
        assert_eq!(run(&app, "t", &id, "select 1").await.ok().rows().len(), 1);

        app.delete(&format!("/api/connections/{id}")).await.ok();
        assert_eq!(app.get("/api/connections").await.json(), json!([]));
        assert_eq!(app.put("/api/connections/gone", form(&db)).await.status, 404);
    })
    .await;
}

#[tokio::test]
async fn connections_can_be_tested_before_saving() {
    both(|db| async move {
        let (app, id) = connected(&db).await;
        let ok = app.post("/api/connections/test", form(&db)).await.ok().json();
        assert!(ok["version"].as_str().unwrap().starts_with(&db.version.to_string()), "{ok}");

        let mut bad = form(&db);
        bad["password"] = json!("wrong");
        let r = app.post("/api/connections/test", bad.clone()).await;
        assert_eq!(r.status, 422);
        assert_eq!(r.json()["error"]["pg"]["sqlstate"], "28P01");

        // Editing a saved connection leaves the password blank and uses the saved one.
        bad["password"] = json!(null);
        bad["id"] = json!(id);
        app.post("/api/connections/test", bad.clone()).await.ok();

        bad["host"] = json!(" ");
        let r = app.post("/api/connections", bad).await;
        assert_eq!((r.status.as_u16(), &r.json()["error"]["code"]), (400, &json!("invalid")));
    })
    .await;
}

#[tokio::test]
async fn urls_fill_the_form() {
    let app = App::new().login().await;
    let url = json!({ "url": "postgres://u:p@h/d?sslmode=require" });
    let fields = app.post("/api/connections/parse-url", url).await.ok().json();
    assert_eq!(fields["host"], "h");
    assert_eq!(fields["password"], "p");
    assert_eq!(fields["sslMode"], "require");
    let r = app.post("/api/connections/parse-url", json!({ "url": "nope" })).await;
    assert_eq!(r.status, 400);
}

#[tokio::test]
async fn environment_connection_is_listed_and_fixed() {
    both(|db| async move {
        let c = db.config.clone();
        let url = format!(
            "postgres://postgres:test@{}:{}/{}?sslmode=disable",
            c.host, c.port, c.database
        );
        let app = App::with(|config| config.database_url = Some(url)).login().await;
        let list = app.get("/api/connections").await.json();
        assert_eq!((&list[0]["id"], &list[0]["name"]), (&json!("env"), &json!("default")));
        assert_eq!(run(&app, "t", "env", "select 1").await.ok().rows().len(), 1);
        assert_eq!(app.delete("/api/connections/env").await.status, 403);
        assert_eq!(app.put("/api/connections/env", form(&db)).await.status, 403);
    })
    .await;
}

#[tokio::test]
async fn rows_arrive_while_the_query_runs() {
    both(|db| async move {
        let (app, id) = connected(&db).await;
        // Postgres sends its output in 8 KB blocks, so each row must be larger than one.
        let script = "select repeat('x', 9000), pg_sleep(0.01) from generate_series(1,400)";
        let body = json!({ "connectionId": id, "script": script });
        let started = Instant::now();
        let response = app.start("POST", "/api/tabs/t/run", Some(body), &[]).await;
        assert_eq!(response.headers()["content-type"], "application/x-ndjson");
        let mut stream = response.into_body().into_data_stream();
        let mut text = String::new();
        while !text.contains("\n[") {
            text += std::str::from_utf8(&stream.next().await.unwrap().unwrap()).unwrap();
        }
        assert!(started.elapsed() < Duration::from_secs(1), "{:?}", started.elapsed());
        assert!(!text.contains("\"done\""));
    })
    .await;
}

#[tokio::test]
async fn results_are_paged_counted_and_cancelled() {
    both(|db| async move {
        let (app, id) = connected(&db).await;
        let sql = "select g, repeat('é', 6000) from generate_series(1,600) g";
        let out = run(&app, "t", &id, sql).await.ok();
        let base = format!("/api/tabs/t/results/{}", out.one("columns")["resultId"]);
        let page = app.get(&format!("{base}/rows?offset=500")).await.ok().lines();
        assert_eq!(page.rows().len(), 100);
        assert_eq!(app.get(&format!("{base}/count")).await.ok().json()["count"], 600);
        let cell = app.get(&format!("{base}/cell?row=0&column=1")).await.ok().json();
        assert_eq!(cell["value"], "é".repeat(6000));

        let r = app.get("/api/tabs/t/results/0/count").await;
        assert_eq!((r.status.as_u16(), &r.json()["error"]["pg"]["kind"]), (422, &json!("expired")));
        assert_eq!(app.get("/api/tabs/none/results/0/count").await.status, 404);

        let (out, _) = tokio::join!(run(&app, "t", &id, "select pg_sleep(30)"), async {
            tokio::time::sleep(Duration::from_millis(300)).await;
            app.post("/api/tabs/t/cancel", json!({})).await.ok()
        });
        assert_eq!(out.one("failed")["error"]["sqlstate"], "57014");
    })
    .await;
}

#[tokio::test]
async fn tabs_are_saved_with_revisions_and_report_transactions() {
    both(|db| async move {
        let (app, id) = connected(&db).await;
        let tab = |sql: &str, revision: i64| {
            json!({ "connectionId": id, "title": "query1", "sql": sql, "position": 0, "revision": revision })
        };
        assert_eq!(app.put("/api/tabs/t", tab("one", 0)).await.ok().json()["revision"], 1);
        let r = app.put("/api/tabs/t", tab("two", 0)).await;
        assert_eq!((r.status.as_u16(), &r.json()["current"]["sql"]), (409, &json!("one")));

        run(&app, "t", &id, "create table x(a int); begin; insert into x values (1)").await.ok();
        assert_eq!(app.get("/api/tabs").await.json()[0]["tx"], "open");
        app.post("/api/ping", json!({ "tabIds": ["t"] })).await.ok();
        app.delete("/api/tabs/t").await.ok();
        assert_eq!(app.get("/api/tabs").await.json(), json!([]));
        assert_eq!(run(&app, "u", &id, "select * from x").await.ok().rows().len(), 0);
        assert_eq!(app.put("/api/tabs/bad%20id", tab("x", 0)).await.status, 400);
    })
    .await;
}

#[tokio::test]
async fn history_records_what_ran() {
    both(|db| async move {
        let (app, id) = connected(&db).await;
        run(&app, "t", &id, "select 1; select nope; select 3").await;
        let path = format!("/api/history?connectionId={id}");
        let items = app.get(&path).await.ok().json();
        assert_eq!(items.as_array().unwrap().len(), 2, "{items}");
        assert_eq!(items[0]["sql"], "select nope");
        assert!(items[0]["error"].as_str().unwrap().contains("nope"));
        assert_eq!((&items[1]["sql"], &items[1]["error"]), (&json!("select 1"), &json!(null)));
        assert!(items[1]["ms"].is_i64());
        assert_eq!(app.get(&format!("{path}&q=nope")).await.json().as_array().unwrap().len(), 1);
        app.delete(&path).await.ok();
        assert_eq!(app.get(&path).await.json(), json!([]));
    })
    .await;
}

#[tokio::test]
async fn settings_accept_known_names_only() {
    let app = App::new().login().await;
    assert_eq!(app.get("/api/settings/theme").await.ok().json()["value"], json!(null));
    app.put("/api/settings/theme", json!({ "value": "dark" })).await.ok();
    assert_eq!(app.get("/api/settings/theme").await.json()["value"], "dark");
    assert_eq!(app.put("/api/settings/other", json!({ "value": "x" })).await.status, 404);
}

#[tokio::test]
async fn unreachable_database_is_reported_before_streaming() {
    let app = App::new().login().await;
    let form = json!({ "name": "", "host": "127.0.0.1", "port": 1, "database": "d", "user": "u",
        "password": "", "sslMode": "prefer", "caCert": null, "readOnly": false, "color": null });
    let saved = app.post("/api/connections", form).await.ok().json();
    assert_eq!(saved["name"], "d on 127.0.0.1");
    let body = json!({ "connectionId": saved["id"], "script": "select 1" });
    let r = app.post("/api/tabs/t/run", body).await;
    assert_eq!(r.status, 422);
    assert_eq!(r.json()["error"]["pg"]["kind"], "refused");
    let body = json!({ "connectionId": "gone", "script": "select 1" });
    assert_eq!(app.post("/api/tabs/t/run", body).await.status, 404);
}

#[tokio::test]
async fn scripts_are_split_for_the_editor() {
    let app = App::new().login().await;
    let r = app.post("/api/split", json!({ "script": "select '😀;'; select 2" })).await.ok();
    assert_eq!(r.json(), json!([{ "start": 0, "end": 12 }, { "start": 14, "end": 22 }]));
    let r = app.post("/api/split", json!({ "script": "drop table t" })).await.ok();
    assert_eq!(r.json(), json!([{ "start": 0, "end": 12, "risk": "drop" }]));
}

#[tokio::test]
async fn a_lost_session_can_be_reopened_without_running_anything() {
    both(|db| async move {
        let (app, id) = connected(&db).await;
        let connect = json!({ "connectionId": id });
        app.post("/api/tabs/t/connect", connect).await.ok();
        assert_eq!(app.get(&format!("/api/history?connectionId={id}")).await.json(), json!([]));
        let sql = "select count(*) from pg_stat_activity
                   where datname = current_database() and application_name = 'Rustgres'";
        let row = db.client().await.query_one(sql, &[]).await.unwrap();
        assert_eq!(row.get::<_, i64>(0), 1);
    })
    .await;
}

#[tokio::test]
async fn the_catalog_is_served_and_ddl_is_flagged() {
    both(|db| async move {
        let (app, id) = connected(&db).await;
        let out = run(&app, "t", &id, "create table orders(id int primary key); select 1").await;
        let flags: Vec<_> = out.all("statement").iter().map(|s| s["ddl"].clone()).collect();
        assert_eq!(flags, [json!(true), json!(false)]);

        let get =
            async |path: &str| app.get(&format!("/api/connections/{id}/catalog/{path}")).await;
        assert_eq!(
            get("schemas").await.json(),
            json!([{ "name": "public", "system": false, "tables": 1 }])
        );
        assert!(get("schemas?system=true").await.json().as_array().unwrap().len() > 2);
        let table = get("objects?schema=public").await.json()[0].clone();
        assert_eq!((&table["name"], &table["kind"]), (&json!("orders"), &json!("table")));
        assert_eq!(get("search?q=RDE").await.json()[0], table);
        let columns = json!([{ "name": "id", "typeName": "integer" }]);
        let tables = json!([{ "name": "orders", "kind": "table", "columns": columns }]);
        let known = get("completion?schema=public").await.json();
        assert_eq!((&known["tables"], &known["functions"]), (&tables, &json!([])));
        let object = get(&format!("object?kind=table&oid={}", table["oid"])).await.ok().json();
        assert_eq!(object, table);
        assert_eq!(get("object?kind=table&oid=1").await.status, 404);
        let drop = format!("statement?action=drop&kind=table&oid={}", table["oid"]);
        assert_eq!(get(&drop).await.ok().json()["sql"], "DROP TABLE public.orders;");
        let create = get("statement?action=createTable&kind=schema&name=My").await.ok().json();
        assert!(create["sql"].as_str().unwrap().starts_with("CREATE TABLE \"My\".new_table"));
        assert_eq!(get("statement?action=explode&kind=table&oid=1").await.status, 400);
        assert_eq!(get("schema?name=public").await.ok().json()["name"], "public");
        assert_eq!(get("schema?name=nope").await.status, 404);
        assert_eq!(get("diagram?schema=public").await.ok().json()["tables"][0]["name"], "orders");
        let details = get(&format!("details?kind=table&oid={}", table["oid"])).await.ok().json();
        assert_eq!(details["columns"][0]["typeName"], "integer");
        assert_eq!(get("details?kind=table&oid=1").await.status, 404);
        assert_eq!(get("details?kind=sofa&oid=1").await.status, 400);

        // The catalog connection is opened again after Postgres ends it.
        db.client()
            .await
            .batch_execute(
                "select pg_terminate_backend(pid) from pg_stat_activity
                 where datname = current_database() and pid <> pg_backend_pid()",
            )
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        get("schemas").await.ok();
    })
    .await;
}

#[tokio::test]
async fn statements_are_explained() {
    both(|db| async move {
        let (app, id) = connected(&db).await;
        let explain = async |statement: &str| {
            let body = json!({ "connectionId": id, "statement": statement, "analyze": true });
            app.post("/api/tabs/t/explain", body).await
        };
        assert!(
            explain("select 1").await.ok().json()["plan"].as_str().unwrap().starts_with("Result")
        );
        assert_eq!(explain("select nope").await.status, 422);
    })
    .await;
}

#[tokio::test]
async fn an_unused_result_does_not_block_schema_changes() {
    both(|db| async move {
        let (app, id) = connected(&db).await;
        let run = async |tab: &str, script: &str| {
            let body = json!({ "connectionId": id, "script": script });
            app.post(&format!("/api/tabs/{tab}/run"), body).await.ok().lines()
        };
        run("a", "create table t as select generate_series(1, 2000) g").await.ok();
        let result = run("a", "select * from t").await.ok().one("columns")["resultId"].clone();
        run("b", "select * from t").await.ok();
        run("b", "insert into t values (0)").await.ok();
        let rows = format!("/api/tabs/a/results/{result}/rows?offset=500");
        app.get(&rows).await.ok().lines().ok();

        run("b", "set lock_timeout = '1s'; alter table t add column x int").await.ok();
        assert_eq!(app.get(&rows).await.ok().lines().one("failed")["error"]["kind"], "expired");
    })
    .await;
}

#[tokio::test]
async fn a_saved_password_goes_only_to_its_server() {
    both(|db| async move {
        let url = "postgres://postgres:test@db.internal/d?sslmode=disable".to_owned();
        let app = App::with(|config| config.database_url = Some(url)).login().await;
        let saved = app.post("/api/connections", form(&db)).await.ok().json();
        let id = saved["id"].as_str().unwrap();
        for (field, value) in [("host", json!("127.0.0.9")), ("port", json!(1))] {
            let mut moved = form(&db);
            moved["password"] = json!(null);
            moved[field] = value;
            let r = app.put(&format!("/api/connections/{id}"), moved.clone()).await;
            assert_eq!((r.status.as_u16(), &r.json()["error"]["code"]), (400, &json!("invalid")));
            moved["id"] = json!(id);
            let r = app.post("/api/connections/test", moved.clone()).await;
            assert_eq!(r.status, 400, "{:?}", r.json());
            moved["id"] = json!("env");
            assert_eq!(app.post("/api/connections/test", moved.clone()).await.status, 400);
        }
        assert_eq!(app.get("/api/connections").await.json()[1]["host"], json!(db.config.host));
        // With the password entered again, the connection may move.
        let mut moved = form(&db);
        moved["host"] = json!("127.0.0.9");
        app.put(&format!("/api/connections/{id}"), moved).await.ok();
    })
    .await;
}
