//! Sorting and filtering the result of a query.

mod common;

use common::{Output, TestDb, both, collect, run};
use rustgres::pg::{
    refine::Refinement,
    session::{Options, Session},
};
use serde_json::{Value, json};

async fn refine(s: &Session, sql: &str, how: Value) -> Output {
    let how: Refinement = serde_json::from_value(how).unwrap();
    collect(|out| s.refine(sql, how, Options::default(), out)).await
}

const PEOPLE: &str =
    "select * from (values (1, 'Ada', null), (2, 'bob', 5), (10, 'O''Neil; --', 7))
    as p(id, name, \"id\") -- people";

fn first(out: &Output) -> Vec<&str> {
    out.rows().iter().map(|row| row[0].as_str().unwrap()).collect()
}

#[tokio::test]
async fn results_are_sorted_by_position() {
    both(|db| async move {
        let s = db.session().await;
        let by = |column: usize, descending: bool| json!({ "sort": [{ "column": column, "descending": descending }] });
        let out = refine(&s, PEOPLE, by(0, true)).await.ok();
        assert_eq!(first(&out), ["10", "2", "1"], "numbers sort as numbers");
        let names: Vec<_> =
            out.one("columns")["columns"].as_array().unwrap().iter().map(|c| &c["name"]).collect();
        assert_eq!(names, [&json!("id"), &json!("name"), &json!("id")]);
        assert_eq!(first(&refine(&s, PEOPLE, by(2, false)).await.ok()), ["2", "10", "1"]);
        let out = refine(&s, PEOPLE, by(3, false)).await;
        assert_eq!(out.one("failed")["error"]["kind"], "rejected");
    })
    .await;
}

#[tokio::test]
async fn filters_treat_values_as_values() {
    both(|db| async move {
        let s = db.session().await;
        let find = async |column: usize, op: &str, value: Option<&str>| {
            let filter = json!({ "column": column, "op": op, "value": value });
            let out = refine(&s, PEOPLE, json!({ "filters": [filter] })).await.ok();
            first(&out).join(",")
        };
        assert_eq!(find(1, "contains", Some("O")).await, "2,10");
        assert_eq!(find(1, "contains", Some("%")).await, "");
        assert_eq!(find(1, "contains", Some("o'neil; --")).await, "10");
        assert_eq!(find(1, "startsWith", Some("A")).await, "1");
        assert_eq!(find(1, "equals", Some("' or true --")).await, "");
        assert_eq!(find(1, "equals", Some("\\' or true --")).await, "");
        assert_eq!(find(0, "equals", Some("10")).await, "10");
        assert_eq!(find(2, "notEquals", Some("5")).await, "1,10");
        assert_eq!(find(0, "greater", Some("9")).await, "10");
        assert_eq!(find(0, "atMost", Some("2")).await, "1,2");
        assert_eq!(find(2, "isNull", None).await, "1");
        assert_eq!(find(2, "isNotNull", None).await, "2,10");

        let both = json!({ "filters": [{ "column": 0, "op": "greater", "value": "1" },
                                       { "column": 1, "op": "contains", "value": "b" }],
                           "sort": [{ "column": 1, "descending": false }] });
        assert_eq!(first(&refine(&s, PEOPLE, both).await.ok()), ["2"]);
        let bad = json!({ "filters": [{ "column": 0, "op": "equals", "value": "x" }] });
        assert_eq!(refine(&s, PEOPLE, bad).await.one("failed")["error"]["sqlstate"], "22P02");
    })
    .await;
}

async fn counted(db: &TestDb) -> i64 {
    db.client().await.query_one("select count(*) from t", &[]).await.unwrap().get(0)
}

#[tokio::test]
async fn what_may_change_data_is_never_run_again() {
    both(|db| async move {
        let s = db.session().await;
        run(
            &s,
            "create table t(a int);
             create function add() returns int language sql as 'insert into t values (1) returning a'",
        )
        .await
        .ok();
        let sort = json!({ "sort": [{ "column": 0, "descending": false }] });
        for sql in ["insert into t values (1) returning a", "select add()", "select 1; select 2", ""] {
            let out = refine(&s, sql, sort.clone()).await;
            assert_eq!(out.one("failed")["error"]["kind"], "rejected", "{sql}");
        }
        assert_eq!(counted(&db).await, 0);
        refine(&s, "select random()", sort).await.ok();
    })
    .await;
}
