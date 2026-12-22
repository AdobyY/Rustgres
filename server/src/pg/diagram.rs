//! The tables of a schema and how their foreign keys connect them.

use super::event::PgFail;
use serde::Serialize;
use tokio_postgres::{Client, Row, types::Type};

#[derive(Debug, Serialize)]
pub struct Diagram {
    /// Every table of the schema, to choose from.
    pub all: Vec<TableName>,
    /// The tables shown, up to the limit. Empty when there are more and none was chosen.
    pub tables: Vec<Table>,
    /// The foreign keys between the tables shown.
    pub keys: Vec<Key>,
}

#[derive(Debug, Serialize)]
pub struct TableName {
    pub oid: u32,
    pub name: String,
}

#[derive(Debug, Serialize)]
pub struct Table {
    pub oid: u32,
    pub name: String,
    pub columns: Vec<Column>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    pub name: String,
    pub type_name: String,
    pub nullable: bool,
    pub primary: bool,
    pub foreign: bool,
    /// Whether no two rows can have the same value in this column alone.
    pub unique: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Key {
    pub name: String,
    /// The table that holds the key.
    pub from: u32,
    pub from_columns: Vec<String>,
    pub to: u32,
    pub to_columns: Vec<String>,
    /// Whether at most one row can refer to each row of the other table.
    pub unique: bool,
    /// Whether a row can refer to none.
    pub optional: bool,
}

pub async fn diagram(
    client: &Client,
    schema: &str,
    chosen: &[u32],
    limit: usize,
) -> Result<Diagram, PgFail> {
    let sql = "
        SELECT c.oid, c.relname::text FROM pg_catalog.pg_class c
        JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
        WHERE n.nspname = $1 AND c.relkind IN ('r', 'p', 'f') AND NOT c.relispartition
        ORDER BY 2";
    let rows = client.query_typed(sql, &[(&schema, Type::NAME)]).await?;
    let all: Vec<TableName> =
        rows.iter().map(|row| TableName { oid: row.get(0), name: row.get(1) }).collect();
    let shown: Vec<&TableName> = match chosen.is_empty() {
        true if all.len() > limit => Vec::new(),
        true => all.iter().collect(),
        false => all.iter().filter(|table| chosen.contains(&table.oid)).take(limit).collect(),
    };
    let ids: Vec<u32> = shown.iter().map(|table| table.oid).collect();
    let mut tables: Vec<Table> = shown
        .iter()
        .map(|table| Table { oid: table.oid, name: table.name.clone(), columns: Vec::new() })
        .collect();
    let (columns, keys) = tokio::try_join!(columns(client, &ids), keys(client, &ids))?;
    for (table, column) in columns {
        if let Some(table) = tables.iter_mut().find(|shown| shown.oid == table) {
            table.columns.push(column);
        }
    }
    Ok(Diagram { all, tables, keys })
}

async fn columns(client: &Client, tables: &[u32]) -> Result<Vec<(u32, Column)>, PgFail> {
    let sql = "
        SELECT a.attrelid, a.attname::text, pg_catalog.format_type(a.atttypid, a.atttypmod),
               NOT a.attnotnull,
               EXISTS (SELECT FROM pg_catalog.pg_constraint o WHERE o.conrelid = a.attrelid
                       AND o.contype = 'p' AND a.attnum = ANY(o.conkey)),
               EXISTS (SELECT FROM pg_catalog.pg_constraint o WHERE o.conrelid = a.attrelid
                       AND o.contype = 'f' AND a.attnum = ANY(o.conkey)),
               EXISTS (SELECT FROM pg_catalog.pg_index i WHERE i.indrelid = a.attrelid
                       AND i.indisunique AND i.indpred IS NULL AND i.indnkeyatts = 1
                       AND i.indkey[0] = a.attnum)
        FROM pg_catalog.pg_attribute a
        WHERE a.attrelid = ANY($1) AND a.attnum > 0 AND NOT a.attisdropped
        ORDER BY a.attrelid, a.attnum";
    let rows = client.query_typed(sql, &[(&tables, Type::OID_ARRAY)]).await?;
    let column = |row: &Row| {
        let column = Column {
            name: row.get(1),
            type_name: row.get(2),
            nullable: row.get(3),
            primary: row.get(4),
            foreign: row.get(5),
            unique: row.get(6),
        };
        (row.get(0), column)
    };
    Ok(rows.iter().map(column).collect())
}

async fn keys(client: &Client, tables: &[u32]) -> Result<Vec<Key>, PgFail> {
    let names = |table: &str, columns: &str| {
        format!(
            "ARRAY(SELECT a.attname::text
                   FROM pg_catalog.unnest(o.{columns}) WITH ORDINALITY AS k(attnum, place)
                   JOIN pg_catalog.pg_attribute a
                     ON a.attrelid = o.{table} AND a.attnum = k.attnum
                   ORDER BY k.place)"
        )
    };
    let sql = format!(
        "SELECT o.conname::text, o.conrelid, {}, o.confrelid, {},
                EXISTS (SELECT FROM pg_catalog.pg_index i WHERE i.indrelid = o.conrelid
                        AND i.indisunique AND i.indpred IS NULL
                        AND ARRAY(SELECT k.attnum
                                  FROM pg_catalog.unnest(i.indkey) WITH ORDINALITY AS k(attnum, place)
                                  WHERE k.place <= i.indnkeyatts) <@ o.conkey),
                EXISTS (SELECT FROM pg_catalog.pg_attribute a WHERE a.attrelid = o.conrelid
                        AND a.attnum = ANY(o.conkey) AND NOT a.attnotnull)
         FROM pg_catalog.pg_constraint o
         WHERE o.contype = 'f' AND o.conparentid = 0
           AND o.conrelid = ANY($1) AND o.confrelid = ANY($1)
         ORDER BY o.conrelid, o.conname",
        names("conrelid", "conkey"),
        names("confrelid", "confkey")
    );
    let rows = client.query_typed(&sql, &[(&tables, Type::OID_ARRAY)]).await?;
    let key = |row: &Row| Key {
        name: row.get(0),
        from: row.get(1),
        from_columns: row.get(2),
        to: row.get(3),
        to_columns: row.get(4),
        unique: row.get(5),
        optional: row.get(6),
    };
    Ok(rows.iter().map(key).collect())
}
