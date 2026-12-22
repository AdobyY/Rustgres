//! Counts, completion, written statements and diagrams.

mod common;

use common::both;
use rustgres::pg::{
    catalog::{Class, completion, details, objects, open, schema, schemas},
    diagram::diagram,
    template::{Action, SchemaAction, schema_statement, statement},
};

const SHOP: &str = "
    create schema \"Odd one\";
    create table people(id int primary key, email text not null unique, \"Full name\" text);
    comment on table people is 'Everyone';
    create table orders(id bigint generated always as identity primary key,
        person int not null references people, helper int references people(id),
        total numeric(10,2) not null default 0, twice numeric generated always as (total * 2) stored);
    create table badge(person int primary key references people, label text);
    create table \"Odd one\".\"T\"(a int);
    create table logs(at date) partition by range (at);
    create table logs_1 partition of logs for values from ('2020-01-01') to ('2021-01-01');
    create view people_view as select id from people;
    create function area(w int, h int default 2) returns int language sql as 'select w * h';
    create procedure tidy(days int) language sql as 'select 1';
    insert into people select g, g::text, null from generate_series(1, 3000) g;
    analyze people;";

#[tokio::test]
async fn schemas_and_tables_have_counts() {
    both(|db| async move {
        db.client().await.batch_execute(SHOP).await.unwrap();
        let c = open(&db.config).await.unwrap();
        let found = schemas(&c, false).await.unwrap();
        let counts: Vec<_> = found.iter().map(|s| (s.name.as_str(), s.tables)).collect();
        assert_eq!(counts, [("Odd one", 1), ("public", 4)]);
        let found = objects(&c, "public").await.unwrap();
        let estimate = |name: &str| found.iter().find(|o| o.name == name).unwrap().estimate;
        assert_eq!((estimate("people"), estimate("people_view")), (Some(3000), None));
        assert_eq!(estimate("orders"), None, "never analyzed");
    })
    .await;
}

#[tokio::test]
async fn completion_knows_types_and_functions() {
    both(|db| async move {
        db.client().await.batch_execute(SHOP).await.unwrap();
        let c = open(&db.config).await.unwrap();
        let known = completion(&c, "public").await.unwrap();
        let people = known.tables.iter().find(|t| t.name == "people").unwrap();
        let columns: Vec<_> =
            people.columns.iter().map(|c| (c.name.as_str(), c.type_name.as_str())).collect();
        assert_eq!(columns, [("id", "integer"), ("email", "text"), ("Full name", "text")]);
        let area = known.functions.iter().find(|f| f.name == "area").unwrap();
        assert_eq!(area.arguments, "w integer, h integer DEFAULT 2");
        assert_eq!(area.returns.as_deref(), Some("integer"));
        let built_in = completion(&c, "pg_catalog").await.unwrap().functions;
        let has = |name: &str| built_in.iter().filter(|f| f.name == name).count();
        assert_eq!((has("date_trunc"), has("count"), has("int4pl"), has("int4in")), (1, 1, 0, 0));
    })
    .await;
}

#[tokio::test]
async fn statements_are_written_for_objects() {
    both(|db| async move {
        let client = db.client().await;
        client.batch_execute(SHOP).await.unwrap();
        let c = open(&db.config).await.unwrap();
        let all = [objects(&c, "public").await.unwrap(), objects(&c, "Odd one").await.unwrap()];
        let write = async |name: &str, action: Action| {
            let object = all.iter().flatten().find(|o| o.name == name).unwrap();
            let class = Class::of(object.kind).unwrap();
            statement(&c, class, object.oid, action).await.unwrap().unwrap().unwrap()
        };
        let select = write("people", Action::Select).await;
        assert_eq!(
            select,
            "SELECT\n    id,\n    email,\n    \"Full name\"\nFROM public.people\nLIMIT 100;"
        );
        let insert = write("orders", Action::Insert).await;
        assert!(
            insert.starts_with("INSERT INTO public.orders (person, helper, total)"),
            "{insert}"
        );
        let update = write("orders", Action::Update).await;
        assert!(update.ends_with("WHERE id = NULL;"), "{update}");
        assert_eq!(write("T", Action::Name).await, "\"Odd one\".\"T\"");
        assert_eq!(write("T", Action::Drop).await, "DROP TABLE \"Odd one\".\"T\";");
        assert_eq!(write("people_view", Action::Drop).await, "DROP VIEW public.people_view;");
        assert_eq!(
            write("area", Action::Drop).await,
            "DROP FUNCTION public.area(w integer, h integer);"
        );
        assert!(write("people", Action::Create).await.starts_with("CREATE TABLE public.people"));

        // Everything written can run, and the templates change nothing.
        client.batch_execute("begin").await.unwrap();
        for (name, action) in [
            ("people", Action::Select),
            ("T", Action::Select),
            ("orders", Action::Update),
            ("T", Action::Update),
            ("area", Action::Select),
            ("tidy", Action::Select),
            ("area", Action::Drop),
            ("tidy", Action::Drop),
            ("T", Action::Drop),
        ] {
            let sql = write(name, action).await;
            client.batch_execute(&sql).await.unwrap_or_else(|e| panic!("{sql}: {e:?}"));
        }
        for action in [SchemaAction::CreateTable, SchemaAction::CreateView, SchemaAction::Drop] {
            let sql = schema_statement(&c, "Odd one", action).await.unwrap();
            client.batch_execute(&sql).await.unwrap_or_else(|e| panic!("{sql}: {e:?}"));
            if action != SchemaAction::Drop {
                let made = sql.split_whitespace().nth(1).unwrap().to_owned();
                let object = if made == "TABLE" { "new_table" } else { "new_view" };
                let drop = format!("drop {made} \"Odd one\".{object}");
                client.batch_execute(&drop).await.unwrap();
            }
        }
        client.batch_execute("rollback").await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn details_have_properties() {
    both(|db| async move {
        db.client().await.batch_execute(SHOP).await.unwrap();
        let c = open(&db.config).await.unwrap();
        let people = objects(&c, "public").await.unwrap();
        let people = people.iter().find(|o| o.name == "people").unwrap();
        let found = details(&c, Class::Relation, people.oid).await.unwrap().unwrap();
        assert_eq!((found.owner.as_str(), found.estimate), ("postgres", Some(3000)));
        assert!(found.total_bytes.unwrap() > found.index_bytes.unwrap());
        assert!(found.index_bytes.unwrap() > 0);
        let public = schema(&c, "public").await.unwrap().unwrap();
        assert_eq!((public.tables, public.views, public.functions), (4, 1, 2));
        assert!(schema(&c, "nope").await.unwrap().is_none());
    })
    .await;
}

#[tokio::test]
async fn diagrams_show_keys_and_cardinality() {
    both(|db| async move {
        db.client().await.batch_execute(SHOP).await.unwrap();
        let c = open(&db.config).await.unwrap();
        let found = diagram(&c, "public", &[], 10).await.unwrap();
        let names: Vec<_> = found.tables.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["badge", "logs", "orders", "people"], "partitions are left out");
        let table = |name: &str| found.tables.iter().find(|t| t.name == name).unwrap();
        let person = &table("orders").columns[1];
        assert_eq!((person.name.as_str(), person.primary, person.foreign), ("person", false, true));
        assert!(table("orders").columns[0].primary && table("people").columns[1].unique);
        let key = |column: &str, from: &str| {
            let from = table(from).oid;
            found.keys.iter().find(|k| k.from == from && k.from_columns == [column]).unwrap()
        };
        assert_eq!(found.keys.len(), 3);
        assert_eq!(
            (key("person", "orders").to, &key("person", "orders").to_columns[..]),
            (table("people").oid, &["id".to_owned()][..])
        );
        assert_eq!(
            (key("person", "orders").unique, key("person", "orders").optional),
            (false, false)
        );
        assert_eq!(
            (key("helper", "orders").unique, key("helper", "orders").optional),
            (false, true)
        );
        assert_eq!((key("person", "badge").unique, key("person", "badge").optional), (true, false));

        // Too many tables are only listed, until some are chosen.
        let few = diagram(&c, "public", &[], 2).await.unwrap();
        assert_eq!((few.all.len(), few.tables.len(), few.keys.len()), (4, 0, 0));
        let chosen = [table("orders").oid, table("people").oid];
        let few = diagram(&c, "public", &chosen, 2).await.unwrap();
        assert_eq!((few.all.len(), few.tables.len(), few.keys.len()), (4, 2, 2));
    })
    .await;
}
