//! What the options of a run change.

mod common;

use common::{Output, both, collect, run};
use rustgres::pg::{
    event::{FailKind, Tx},
    registry::{Limits, Registry},
    session::{Options, Session},
};
use serde_json::json;
use std::time::{Duration, Instant};

async fn run_with(s: &Session, script: &str, options: Options) -> Output {
    collect(|out| s.run(script, options, out)).await
}

#[tokio::test]
async fn a_row_limit_applies_to_the_whole_result() {
    both(|db| async move {
        let s = db.session().await;
        let limit = Options { row_limit: Some(700), ..Options::default() };
        let out = run_with(&s, "select g, g as g from generate_series(1, 5000) g -- all", limit)
            .await
            .ok();
        assert_eq!(out.one("columns")["limit"], 700);
        assert_eq!(out.one("columns")["columns"][1]["name"], "g");
        assert_eq!((out.rows().len(), &out.one("done")["end"]), (500, &json!("more")));
        let id = out.one("columns")["resultId"].as_u64().unwrap();
        assert_eq!(s.count(id).await.unwrap(), 700);

        // The text shown and the position of an error are those of the user's statement.
        let out = run_with(&s, "select nope", limit).await;
        assert_eq!(out.one("statement")["sql"], "select nope");
        assert_eq!(out.one("failed")["error"]["position"], 7);
    })
    .await;
}

#[tokio::test]
async fn a_row_limit_never_skips_a_change() {
    both(|db| async move {
        let s = db.session().await;
        run(&s, "create table t(a int); create sequence q").await.ok();
        let limit = Options { row_limit: Some(2), ..Options::default() };
        let insert = "insert into t select generate_series(1, 5) returning a";
        let out = run_with(&s, insert, limit).await.ok();
        assert_eq!((out.rows().len(), out.one("columns").get("limit")), (5, None));
        let out = run_with(&s, "select nextval('q') from t", limit).await.ok();
        assert_eq!((out.rows().len(), out.one("columns").get("limit")), (5, None));
        let last = run(&s, "select last_value from q").await.ok();
        assert_eq!(last.rows(), [&json!(["5"])]);
    })
    .await;
}

#[tokio::test]
async fn a_timeout_is_a_failure_that_names_the_limit() {
    both(|db| async move {
        let s = db.session().await;
        let options = Options { timeout_ms: Some(200), ..Options::default() };
        let started = Instant::now();
        let out = run_with(&s, "select 1; select pg_sleep(30); select 2", options).await;
        assert!(started.elapsed() < Duration::from_secs(5));
        let failed = out.one("failed");
        assert_eq!((&failed["index"], &failed["error"]["kind"]), (&json!(1), &json!("sql")));
        let message = failed["error"]["message"].as_str().unwrap();
        assert!(message.contains("0.2 s"), "{message}");
        assert!(failed["ms"].as_u64().unwrap() >= 200);
        run_with(&s, "select 1", options).await.ok();
    })
    .await;
}

#[tokio::test]
async fn a_cancelled_statement_is_told_apart_from_a_failure() {
    both(|db| async move {
        let s = db.session().await;
        let (out, ()) = tokio::join!(run(&s, "select pg_sleep(30)"), async {
            tokio::time::sleep(Duration::from_millis(200)).await;
            s.cancel().await.unwrap();
        });
        let failed = out.one("failed");
        assert_eq!(failed["error"]["kind"], "cancelled");
        assert_eq!(failed["error"]["sqlstate"], "57014");

        // A limit that the user set in Postgres is not a cancel.
        let out = run(&s, "set statement_timeout = 100; select pg_sleep(30)").await;
        assert_eq!(out.one("failed")["error"]["kind"], "sql");
    })
    .await;
}

#[tokio::test]
async fn without_auto_commit_a_transaction_opens_by_itself() {
    both(|db| async move {
        let s = db.session().await;
        let manual = Options { autocommit: false, ..Options::default() };
        let out =
            run_with(&s, "create table t(a int); insert into t values (1)", manual).await.ok();
        assert_eq!(out.one("tx")["state"], "open");
        run_with(&s, "rollback", manual).await.ok();
        assert_eq!(s.tx(), Tx::Auto);
        let out = run(&s, "select to_regclass('t')").await.ok();
        assert_eq!(out.rows(), [&json!([null])]);

        // Postgres refuses these inside a transaction.
        run_with(&s, "vacuum", manual).await.ok();
        assert_eq!(s.tx(), Tx::Auto);
        run(&s, "create table t(a int)").await.ok();
        run_with(&s, "create index concurrently i on t (a)", manual).await.ok();
        assert_eq!(s.tx(), Tx::Auto);
        run_with(&s, "begin; select 1; commit", manual).await.ok();
        assert_eq!(s.tx(), Tx::Auto);
    })
    .await;
}

#[tokio::test]
async fn a_default_schema_is_searched_first() {
    both(|db| async move {
        let client = db.client().await;
        let setup = "create schema \"my sch,ema\\\\\"; create table \"my sch,ema\\\\\".t(a int);
                     create table public.p(a int)";
        client.batch_execute(&setup.replace("\\\\", "\\")).await.unwrap();
        let mut config = db.config.clone();
        config.default_schema = Some("my sch,ema\\".into());
        config.read_only = true;
        let s = Session::open(&config).await.unwrap();
        let out = run(&s, "select current_schema(); select * from t; select * from p").await.ok();
        assert_eq!(out.rows(), [&json!(["my sch,ema\\"])]);
        let out = run(&s, "reset all; create table x(a int)").await;
        assert_eq!(out.one("failed")["error"]["sqlstate"], "25006");
    })
    .await;
}

#[tokio::test]
async fn a_lost_connection_is_reopened_only_when_allowed() {
    both(|db| async move {
        let r = Registry::new(Limits::default());
        // A new tab always opens.
        r.reopen("tab", &db.config, false).await.unwrap();
        let kill = "select pg_terminate_backend(pid) from pg_stat_activity
                    where datname = current_database() and pid <> pg_backend_pid()";
        db.client().await.batch_execute(kill).await.unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        for _ in 0..2 {
            let fail = r.reopen("tab", &db.config, false).await.err().unwrap();
            assert_eq!(fail.kind, FailKind::Connection);
            assert!(fail.message.contains("Reconnect"), "{}", fail.message);
        }
        r.get_or_open("tab", &db.config).await.unwrap();
        r.reopen("tab", &db.config, false).await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn after_a_lost_transaction_nothing_connects_by_itself() {
    both(|db| async move {
        let r = Registry::new(Limits::default());
        run(&r.reopen("tab", &db.config, false).await.unwrap(), "begin").await.ok();
        let kill = "select pg_terminate_backend(pid) from pg_stat_activity
                    where datname = current_database() and pid <> pg_backend_pid()";
        db.client().await.batch_execute(kill).await.unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        for _ in 0..3 {
            let fail = r.reopen("tab", &db.config, false).await.err().unwrap();
            assert_eq!(fail.kind, FailKind::Connection);
        }
        r.get_or_open("tab", &db.config).await.unwrap();
        r.reopen("tab", &db.config, false).await.unwrap();
    })
    .await;
}
