mod common;

use common::{both, run};
use rustgres::pg::event::{FailKind, Tx};

#[tokio::test]
async fn plans_are_text() {
    both(|db| async move {
        let s = db.session().await;
        run(&s, "create table t(a int); insert into t select generate_series(1, 5)").await.ok();
        let plan = s.explain("select * from t where a > 1 -- all", false).await.unwrap();
        assert!(
            plan.starts_with("Seq Scan on t") && plan.contains("\n  Filter: (a > 1)"),
            "{plan}"
        );
        assert!(!plan.contains("actual time"));
        let plan = s.explain("select * from t;", true).await.unwrap();
        assert!(plan.contains("actual time") && plan.contains("Execution Time"), "{plan}");
    })
    .await;
}

#[tokio::test]
async fn analyzing_changes_nothing() {
    both(|db| async move {
        let s = db.session().await;
        run(&s, "create table t(a int); insert into t select generate_series(1, 5)").await.ok();
        let count = async || run(&s, "select count(*) from t").await.ok().rows()[0][0].clone();
        assert!(s.explain("delete from t", true).await.unwrap().contains("Delete on t"));
        assert_eq!((count().await, s.tx()), ("5".into(), Tx::Auto));

        run(&s, "begin; delete from t where a = 1").await.ok();
        s.explain("delete from t", true).await.unwrap();
        assert_eq!((count().await, s.tx()), ("4".into(), Tx::Open));
        assert!(s.explain("select nope", false).await.is_err());
        assert_eq!((count().await, s.tx()), ("4".into(), Tx::Open));
        // An open result does not get in the way.
        run(&s, "select generate_series(1, 2000)").await.ok();
        s.explain("select 1", true).await.unwrap();
        run(&s, "commit").await.ok();
        assert_eq!(count().await, "4");
    })
    .await;
}

#[tokio::test]
async fn unsuitable_statements_are_refused() {
    both(|db| async move {
        let s = db.session().await;
        for statement in ["select 1; select 2", "", "-- nothing"] {
            let fail = s.explain(statement, false).await.unwrap_err();
            assert_eq!(fail.kind, FailKind::Rejected, "{statement}");
        }
        let fail = s.explain("create table t(a int)", true).await.unwrap_err();
        assert_eq!(fail.sqlstate.as_deref(), Some("42601"));
        // Positions count from the start of the statement, past the accent and the emoji.
        let fail = s.explain("select 'é😀', nope", false).await.unwrap_err();
        assert_eq!((fail.sqlstate.as_deref(), fail.position), (Some("42703"), Some(14)));
        assert_eq!(s.tx(), Tx::Auto);
        run(&s, "select 1").await.ok();
    })
    .await;
}
