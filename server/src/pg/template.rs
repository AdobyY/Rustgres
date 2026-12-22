//! Statements written for the user to read and change. Nothing here runs them.
//!
//! Running a template before changing it changes no data.

use super::{
    catalog::{self, Class, Column, Details},
    event::{FailKind, PgFail},
};
use serde::Deserialize;
use tokio_postgres::{Client, types::Type};

/// Rows a written `SELECT` asks for.
const ROWS: u32 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    /// Its full name, quoted where that is needed.
    Name,
    /// Reads a table, or calls a function.
    Select,
    Insert,
    Update,
    Create,
    Drop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SchemaAction {
    Name,
    CreateTable,
    CreateView,
    Drop,
}

pub async fn schema_statement(
    client: &Client,
    schema: &str,
    action: SchemaAction,
) -> Result<String, PgFail> {
    let sql = "SELECT pg_catalog.quote_ident($1)";
    let schema: String = client.query_typed(sql, &[(&schema, Type::TEXT)]).await?[0].get(0);
    Ok(match action {
        SchemaAction::Name => schema,
        SchemaAction::CreateTable => format!(
            "CREATE TABLE {schema}.new_table (\n    \
                 id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,\n    \
                 name text NOT NULL,\n    \
                 created_at timestamptz NOT NULL DEFAULT now()\n);"
        ),
        SchemaAction::CreateView => {
            format!("CREATE VIEW {schema}.new_view AS\nSELECT 1 AS example;")
        }
        SchemaAction::Drop => format!("DROP SCHEMA {schema};"),
    })
}

/// Writes a statement for one object. The outer `None` means the object no longer exists, the
/// inner one that there is no such statement for it.
pub async fn statement(
    client: &Client,
    class: Class,
    oid: u32,
    action: Action,
) -> Result<Option<Option<String>>, PgFail> {
    let Some(object) = catalog::details(client, class, oid).await? else { return Ok(None) };
    let sql = "SELECT pg_catalog.format('%I.%I', $1::text, $2::text)";
    let params: [(&(dyn tokio_postgres::types::ToSql + Sync), Type); 2] =
        [(&object.schema, Type::TEXT), (&object.name, Type::TEXT)];
    let name: String = client.query_typed(sql, &params).await?[0].get(0);
    let reads_rows = class == Class::Relation && object.kind != "sequence";
    Ok(Some(match action {
        Action::Name => Some(name),
        Action::Create => object.ddl,
        Action::Drop => Some(drop(client, &object, &name).await?),
        Action::Select if reads_rows => Some(select(&object, &name)),
        Action::Select if class == Class::Function => call(client, &object, &name).await?,
        Action::Select if object.kind == "sequence" => {
            Some(format!("SELECT last_value, is_called FROM {name};"))
        }
        Action::Insert if reads_rows => Some(insert(&object, &name)),
        Action::Update if reads_rows => update(client, &object, &name).await?,
        _ => None,
    }))
}

fn select(table: &Details, name: &str) -> String {
    let columns: Vec<&str> = table.columns.iter().map(|column| column.quoted.as_str()).collect();
    let columns = if columns.is_empty() { "*".to_owned() } else { columns.join(",\n    ") };
    format!("SELECT\n    {columns}\nFROM {name}\nLIMIT {ROWS};")
}

/// The columns that a statement may set.
fn writable(table: &Details) -> Vec<&Column> {
    let columns = table.columns.iter();
    columns.filter(|column| column.generated.is_empty() && column.identity != "a").collect()
}

/// One line for each column, with its type in a comment.
fn lines(columns: &[&Column], write: impl Fn(&Column) -> (String, &'static str)) -> String {
    let line = |(i, column): (usize, &&Column)| {
        let (text, note) = write(column);
        let comma = if i + 1 == columns.len() { "" } else { "," };
        // A quoted type name may hold a line break, which would end the comment.
        let type_name = column.type_name.replace(['\n', '\r'], " ");
        format!("    {text}{comma} -- {type_name}{note}")
    };
    columns.iter().enumerate().map(line).collect::<Vec<_>>().join("\n")
}

fn insert(table: &Details, name: &str) -> String {
    let columns = writable(table);
    if columns.is_empty() {
        return format!("INSERT INTO {name} DEFAULT VALUES;");
    }
    let names: Vec<&str> = columns.iter().map(|column| column.quoted.as_str()).collect();
    let value = |column: &Column| {
        let has_default = column.default.is_some() || !column.identity.is_empty();
        let note = if column.nullable || has_default { "" } else { ", required" };
        (if has_default { "DEFAULT" } else { "NULL" }.to_owned(), note)
    };
    format!("INSERT INTO {name} ({})\nVALUES (\n{}\n);", names.join(", "), lines(&columns, value))
}

async fn update(client: &Client, table: &Details, name: &str) -> Result<Option<String>, PgFail> {
    let columns = writable(table);
    if columns.is_empty() {
        return Ok(None);
    }
    let set = lines(&columns, |column| (format!("{0} = {0}", column.quoted), ""));
    let key = catalog::table_meta(client, &table.schema, &table.name).await?.primary_key;
    let key: Vec<String> = table
        .columns
        .iter()
        .filter(|column| key.contains(&column.name))
        .map(|column| format!("{} = NULL", column.quoted))
        .collect();
    // Either way it matches no row until the user says which.
    let rows = if key.is_empty() { "false".to_owned() } else { key.join(" AND ") };
    Ok(Some(format!("UPDATE {name}\nSET\n{set}\nWHERE {rows};")))
}

async fn call(client: &Client, function: &Details, name: &str) -> Result<Option<String>, PgFail> {
    let sql = "
        SELECT ARRAY(SELECT pg_catalog.format_type(t, NULL)
                     FROM pg_catalog.unnest(proargtypes) WITH ORDINALITY AS a(t, place)
                     ORDER BY place),
               proargnames
        FROM pg_catalog.pg_proc WHERE oid = $1";
    let rows = client.query_typed(sql, &[(&function.oid, Type::OID)]).await?;
    let Some(row) = rows.first() else { return Ok(None) };
    let types: Vec<String> = row.get(0);
    let names: Option<Vec<String>> = row.get(1);
    let argument = |(i, type_name): (usize, &String)| match names
        .as_ref()
        .and_then(|names| names.get(i))
        .filter(|name| !name.is_empty())
    {
        Some(name) => format!("NULL::{type_name} /* {} */", name.replace("*/", "")),
        None => format!("NULL::{type_name}"),
    };
    let arguments: Vec<String> = types.iter().enumerate().map(argument).collect();
    let call = format!("{name}({})", arguments.join(", "));
    Ok(match function.kind {
        "procedure" => Some(format!("CALL {call};")),
        "function" => Some(format!("SELECT * FROM {call};")),
        // An aggregate needs rows to work on.
        _ => None,
    })
}

async fn drop(client: &Client, object: &Details, name: &str) -> Result<String, PgFail> {
    let kind = object.kind.to_uppercase();
    if Class::of(object.kind) != Some(Class::Function) {
        return Ok(format!("DROP {kind} {name};"));
    }
    let sql = "SELECT pg_catalog.pg_get_function_identity_arguments($1)";
    let rows = client.query_typed(sql, &[(&object.oid, Type::OID)]).await?;
    let arguments: Option<String> = rows.first().and_then(|row| row.get(0));
    let arguments = arguments
        .ok_or_else(|| PgFail::new(FailKind::Rejected, "The function no longer exists."))?;
    // Postgres writes an aggregate without arguments as `count(*)`.
    let arguments = match (object.kind, arguments.as_str()) {
        ("aggregate", "") => "*",
        (_, arguments) => arguments,
    };
    Ok(format!("DROP {kind} {name}({arguments});"))
}
