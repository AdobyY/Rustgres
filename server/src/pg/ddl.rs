//! Statements that would create an object again. Postgres writes most of them; `CREATE TABLE`,
//! sequences and types are put together here.
//!
//! Owners, privileges and row data are left out.

use super::{
    catalog::{Column, Details},
    event::PgFail,
};
use std::fmt::Write;
use tokio_postgres::{Client, Row, types::Type};

/// A text constant.
pub fn literal(text: &str) -> String {
    let doubled = text.replace('\'', "''");
    match text.contains('\\') {
        // An E string means the same whatever standard_conforming_strings says.
        true => format!("E'{}'", doubled.replace('\\', "\\\\")),
        false => format!("'{doubled}'"),
    }
}

pub(super) fn comment(kind: &str, target: &str, text: &str) -> String {
    format!("COMMENT ON {kind} {target} IS {};\n", literal(text))
}

async fn one(client: &Client, sql: &str, oid: u32) -> Result<Row, PgFail> {
    let rows = client.query_typed(sql, &[(&oid, Type::OID)]).await?;
    rows.into_iter().next().ok_or_else(|| {
        PgFail::new(super::event::FailKind::Rejected, "The object no longer exists.")
    })
}

struct Sequence {
    name: String,
    type_name: String,
    options: String,
}

/// Reads a sequence, writing only the options that differ from what Postgres would choose.
async fn read_sequence(client: &Client, oid: u32) -> Result<Sequence, PgFail> {
    let sql = "
        SELECT pg_catalog.format('%I.%I', n.nspname, c.relname),
               pg_catalog.format_type(s.seqtypid, NULL),
               s.seqstart, s.seqincrement, s.seqmin, s.seqmax, s.seqcache, s.seqcycle
        FROM pg_catalog.pg_sequence s
        JOIN pg_catalog.pg_class c ON c.oid = s.seqrelid
        JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
        WHERE s.seqrelid = $1";
    let row = one(client, sql, oid).await?;
    let type_name: String = row.get(1);
    let [start, increment, min, max, cache]: [i64; 5] = [2, 3, 4, 5, 6].map(|i| row.get(i));
    let (lowest, highest) = match type_name.as_str() {
        "smallint" => (i16::MIN.into(), i16::MAX.into()),
        "integer" => (i32::MIN.into(), i32::MAX.into()),
        _ => (i64::MIN, i64::MAX),
    };
    let usual = if increment > 0 { (1, highest) } else { (lowest, -1) };
    let mut options = Vec::new();
    if increment != 1 {
        options.push(format!("INCREMENT BY {increment}"));
    }
    if min != usual.0 {
        options.push(format!("MINVALUE {min}"));
    }
    if max != usual.1 {
        options.push(format!("MAXVALUE {max}"));
    }
    if start != if increment > 0 { min } else { max } {
        options.push(format!("START WITH {start}"));
    }
    if cache != 1 {
        options.push(format!("CACHE {cache}"));
    }
    if row.get(7) {
        options.push("CYCLE".into());
    }
    Ok(Sequence { name: row.get(0), type_name, options: options.join(" ") })
}

impl Sequence {
    fn create(&self) -> String {
        let mut sql = format!("CREATE SEQUENCE {}", self.name);
        if self.type_name != "bigint" {
            let _ = write!(sql, " AS {}", self.type_name);
        }
        if !self.options.is_empty() {
            let _ = write!(sql, " {}", self.options);
        }
        sql + ";\n"
    }
}

pub(super) async fn sequence(client: &Client, oid: u32, _name: &str) -> Result<String, PgFail> {
    Ok(read_sequence(client, oid).await?.create())
}

pub(super) async fn view(client: &Client, view: &Details, name: &str) -> Result<String, PgFail> {
    let sql = "
        SELECT pg_catalog.pg_get_viewdef(oid, true),
               pg_catalog.array_to_string(reloptions, ', ')
        FROM pg_catalog.pg_class WHERE oid = $1";
    let row = one(client, sql, view.oid).await?;
    let (body, options): (String, Option<String>) = (row.get(0), row.get(1));
    let kind = view.kind.to_uppercase();
    let options = options.map(|o| format!(" WITH ({o})")).unwrap_or_default();
    let mut sql = format!("CREATE {kind} {name}{options} AS\n{};\n", body.trim_end_matches(';'));
    append_extras(&mut sql, view, name);
    Ok(sql)
}

/// Adds the indexes, triggers and column comments that need statements of their own.
fn append_extras(sql: &mut String, relation: &Details, name: &str) {
    for index in relation.indexes.iter().filter(|index| !index.implied) {
        let _ = writeln!(sql, "{};", index.definition);
    }
    for trigger in relation.triggers.iter().filter(|trigger| trigger.local) {
        let _ = writeln!(sql, "{};", trigger.definition);
    }
    for column in &relation.columns {
        if let Some(text) = &column.comment {
            sql.push_str(&comment("COLUMN", &format!("{name}.{}", column.quoted), text));
        }
    }
}

pub(super) async fn table(client: &Client, table: &Details, name: &str) -> Result<String, PgFail> {
    let sql = "
        SELECT c.relpersistence = 'u',
               CASE WHEN c.relispartition THEN pg_catalog.pg_get_expr(c.relpartbound, c.oid) END,
               CASE WHEN c.relkind = 'p' THEN pg_catalog.pg_get_partkeydef(c.oid) END,
               ARRAY(SELECT pg_catalog.format('%I.%I', n.nspname, p.relname)
                     FROM pg_catalog.pg_inherits i
                     JOIN pg_catalog.pg_class p ON p.oid = i.inhparent
                     JOIN pg_catalog.pg_namespace n ON n.oid = p.relnamespace
                     WHERE i.inhrelid = c.oid ORDER BY i.inhseqno),
               pg_catalog.array_to_string(c.reloptions, ', '),
               c.relrowsecurity, c.relforcerowsecurity,
               (SELECT pg_catalog.format(' SERVER %I', s.srvname) || COALESCE(' OPTIONS (' ||
                    (SELECT pg_catalog.string_agg(
                         pg_catalog.format('%I %L', o.option_name, o.option_value), ', ')
                     FROM pg_catalog.pg_options_to_table(f.ftoptions) o) || ')', '')
                FROM pg_catalog.pg_foreign_table f
                JOIN pg_catalog.pg_foreign_server s ON s.oid = f.ftserver
                WHERE f.ftrelid = c.oid)
        FROM pg_catalog.pg_class c WHERE c.oid = $1";
    let row = one(client, sql, table.oid).await?;
    let bound: Option<String> = row.get(1);
    let parents: Vec<String> = row.get(3);
    let is_partition = bound.is_some();

    let mut before = String::new();
    let mut after = String::new();
    let mut lines = Vec::new();
    for column in table.columns.iter().filter(|column| column.local && !is_partition) {
        let mut identity = String::new();
        if let Some(sequence) = column.sequence {
            let sequence = read_sequence(client, sequence).await?;
            if column.identity.is_empty() {
                before.push_str(&sequence.create());
                let owner = format!("{name}.{}", column.quoted);
                let _ = writeln!(after, "ALTER SEQUENCE {} OWNED BY {owner};", sequence.name);
            } else if !sequence.options.is_empty() {
                identity = format!(" ({})", sequence.options);
            }
        }
        lines.push(column_line(column, &identity));
    }
    for constraint in table.constraints.iter().filter(|constraint| constraint.local) {
        lines.push(format!("CONSTRAINT {} {}", constraint.quoted, constraint.definition));
    }

    let mut create = String::from("CREATE ");
    if row.get(0) {
        create.push_str("UNLOGGED ");
    }
    let _ = write!(create, "{} {name}", table.kind.to_uppercase());
    if is_partition {
        let _ = write!(create, " PARTITION OF {}", parents.join(", "));
    }
    if !lines.is_empty() {
        let _ = write!(create, " (\n    {}\n)", lines.join(",\n    "));
    } else if !is_partition {
        create.push_str(" ()");
    }
    if let Some(bound) = bound {
        let _ = write!(create, " {bound}");
    } else if !parents.is_empty() {
        let _ = write!(create, " INHERITS ({})", parents.join(", "));
    }
    if let Some(key) = row.get::<_, Option<String>>(2) {
        let _ = write!(create, " PARTITION BY {key}");
    }
    if let Some(options) = row.get::<_, Option<String>>(4) {
        let _ = write!(create, " WITH ({options})");
    }
    if let Some(server) = row.get::<_, Option<String>>(7) {
        create.push_str(&server);
    }

    let mut sql = format!("{before}{create};\n{after}");
    append_extras(&mut sql, table, name);
    if row.get(5) {
        let _ = writeln!(sql, "ALTER TABLE {name} ENABLE ROW LEVEL SECURITY;");
    }
    if row.get(6) {
        let _ = writeln!(sql, "ALTER TABLE {name} FORCE ROW LEVEL SECURITY;");
    }
    for policy in policies(client, table.oid, name).await? {
        let _ = writeln!(sql, "{policy};");
    }
    Ok(sql)
}

fn column_line(column: &Column, identity_options: &str) -> String {
    let mut line = format!("{} {}", column.quoted, column.type_name);
    if let Some(collation) = &column.collation {
        let _ = write!(line, " COLLATE {collation}");
    }
    match (column.identity.as_str(), column.generated.as_str(), &column.default) {
        ("a", ..) => {
            let _ = write!(line, " GENERATED ALWAYS AS IDENTITY{identity_options}");
        }
        ("d", ..) => {
            let _ = write!(line, " GENERATED BY DEFAULT AS IDENTITY{identity_options}");
        }
        (_, "s", Some(value)) => {
            let _ = write!(line, " GENERATED ALWAYS AS ({value}) STORED");
        }
        (_, "v", Some(value)) => {
            let _ = write!(line, " GENERATED ALWAYS AS ({value}) VIRTUAL");
        }
        (_, _, Some(value)) => {
            let _ = write!(line, " DEFAULT {value}");
        }
        _ => {}
    }
    if !column.nullable {
        line.push_str(" NOT NULL");
    }
    line
}

async fn policies(client: &Client, table: u32, name: &str) -> Result<Vec<String>, PgFail> {
    let sql = "
        SELECT pg_catalog.quote_ident(p.polname), p.polpermissive, p.polcmd::text,
               ARRAY(SELECT CASE r.role WHEN 0 THEN 'PUBLIC'
                                 ELSE pg_catalog.quote_ident(pg_catalog.pg_get_userbyid(r.role)) END
                     FROM pg_catalog.unnest(p.polroles) AS r(role)),
               pg_catalog.pg_get_expr(p.polqual, p.polrelid),
               pg_catalog.pg_get_expr(p.polwithcheck, p.polrelid)
        FROM pg_catalog.pg_policy p WHERE p.polrelid = $1 ORDER BY p.polname";
    let rows = client.query_typed(sql, &[(&table, Type::OID)]).await?;
    let policy = |row: &Row| {
        let (quoted, permissive): (&str, bool) = (row.get(0), row.get(1));
        let command = match row.get(2) {
            "r" => "SELECT",
            "a" => "INSERT",
            "w" => "UPDATE",
            "d" => "DELETE",
            _ => "ALL",
        };
        let roles = row.get::<_, Vec<String>>(3).join(", ");
        let mut sql = format!("CREATE POLICY {quoted} ON {name}");
        if !permissive {
            sql.push_str(" AS RESTRICTIVE");
        }
        let _ = write!(sql, " FOR {command} TO {roles}");
        if let Some(using) = row.get::<_, Option<String>>(4) {
            let _ = write!(sql, " USING ({using})");
        }
        if let Some(check) = row.get::<_, Option<String>>(5) {
            let _ = write!(sql, " WITH CHECK ({check})");
        }
        sql
    };
    Ok(rows.iter().map(policy).collect())
}

pub(super) async fn function(
    client: &Client,
    function: &Details,
) -> Result<Option<String>, PgFail> {
    if function.kind == "aggregate" {
        return Ok(None);
    }
    let row = one(client, "SELECT pg_catalog.pg_get_functiondef($1)", function.oid).await?;
    Ok(Some(format!("{};\n", row.get::<_, String>(0).trim_end())))
}

/// Base types have no definition: they need functions written in C.
pub(super) async fn type_(client: &Client, oid: u32, name: &str) -> Result<Option<String>, PgFail> {
    let sql = "
        SELECT t.typtype::text, pg_catalog.format_type(t.typbasetype, t.typtypmod),
               t.typnotnull, t.typdefault,
               ARRAY(SELECT pg_catalog.quote_literal(e.enumlabel) FROM pg_catalog.pg_enum e
                     WHERE e.enumtypid = t.oid ORDER BY e.enumsortorder),
               ARRAY(SELECT pg_catalog.format('CONSTRAINT %I %s', o.conname,
                                              pg_catalog.pg_get_constraintdef(o.oid, true))
                     FROM pg_catalog.pg_constraint o
                     WHERE o.contypid = t.oid AND o.contype = 'c' ORDER BY o.conname),
               (SELECT pg_catalog.format_type(r.rngsubtype, NULL)
                FROM pg_catalog.pg_range r WHERE r.rngtypid = t.oid),
               t.typrelid
        FROM pg_catalog.pg_type t WHERE t.oid = $1";
    let row = one(client, sql, oid).await?;
    Ok(Some(match row.get(0) {
        "e" => {
            let labels: Vec<String> = row.get(4);
            format!("CREATE TYPE {name} AS ENUM ({});\n", labels.join(", "))
        }
        "c" => {
            let columns = super::catalog::columns(client, row.get(7)).await?;
            let lines: Vec<String> = columns.iter().map(|c| column_line(c, "")).collect();
            format!("CREATE TYPE {name} AS (\n    {}\n);\n", lines.join(",\n    "))
        }
        "d" => {
            let mut sql = format!("CREATE DOMAIN {name} AS {}", row.get::<_, &str>(1));
            if let Some(default) = row.get::<_, Option<&str>>(3) {
                let _ = write!(sql, " DEFAULT {default}");
            }
            if row.get(2) {
                sql.push_str(" NOT NULL");
            }
            for constraint in row.get::<_, Vec<String>>(5) {
                let _ = write!(sql, " {constraint}");
            }
            sql + ";\n"
        }
        "r" => format!("CREATE TYPE {name} AS RANGE (subtype = {});\n", row.get::<_, &str>(6)),
        _ => return Ok(None),
    }))
}
