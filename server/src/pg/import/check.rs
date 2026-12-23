//! Finds the values that do not fit their columns, before any of them is written.
//!
//! An explicit cast cuts a long text short without a word, so the values have to be judged by the
//! function that reads the type.

use super::{Import, ImportFail, MAX_MESSAGE, MAX_PROBLEMS, Problem, Rows, STAGE, Target, shorten};
use crate::pg::{ddl::literal, event::FailKind};
use tokio_postgres::{Client, error::SqlState};

const SAVEPOINT: &str = "rustgres_check";

/// How one column is checked. `invalid` is a condition on a row, `message` says what is wrong.
struct Check {
    invalid: String,
    message: String,
}

impl Check {
    /// Asks Postgres 16 or later. `column` is the one in the temporary table.
    fn quick(column: &str, target: &Target) -> Check {
        let name = literal(&target.type_name);
        let valid = format!("pg_catalog.pg_input_is_valid({column}, {name})");
        let message = format!("(pg_catalog.pg_input_error_info({column}, {name})).message");
        if !target.shortens {
            return Check { invalid: format!("{valid} IS FALSE"), message };
        }
        let short = is_shortened(column, &target.type_name, column);
        let too_long = too_long(target);
        Check {
            invalid: format!("CASE WHEN {valid} THEN {short} ELSE {column} IS NOT NULL END"),
            message: format!(
                "CASE WHEN {valid} THEN CASE WHEN {short} THEN {too_long} END ELSE {message} END"
            ),
        }
    }

    /// Calls the function that `slow_function` creates.
    fn slow(column: &str) -> Check {
        let message = format!("pg_temp.rustgres_check_{column}({column})");
        Check { invalid: format!("{message} IS NOT NULL"), message }
    }
}

/// Tries to store a value in a variable of the type, and returns the error. This works for every
/// type and version, but is slower.
///
/// PL/pgSQL does not assign a text to a variable with fields, so such a type is cast instead. That
/// is safe there: only its fields have a length, and reading a field never cuts it. The result is
/// stored as a text, so that Postgres has to work it out.
fn slow_function(column: &str, target: &Target) -> String {
    let type_name = &target.type_name;
    let compare = match target.shortens {
        true => {
            let short = is_shortened("v", "text", "$1");
            format!("IF {short} THEN RETURN {}; END IF;", too_long(target))
        }
        false => String::new(),
    };
    let variable = match target.composite {
        true => format!("v text := $1::{type_name}::text"),
        false => format!("v {type_name} := $1"),
    };
    // The variable gets its value inside the outer block, which catches the error.
    let body = format!(
        "BEGIN
            DECLARE {variable};
            BEGIN {compare} RETURN NULL; END;
        EXCEPTION WHEN others THEN RETURN sqlerrm;
        END"
    );
    format!(
        "CREATE FUNCTION pg_temp.rustgres_check_{column}(text) RETURNS text
         LANGUAGE plpgsql STRICT AS {};\n",
        literal(&body)
    )
}

/// A condition: the value is not the same any more after Postgres has read it as this type.
fn is_shortened(value: &str, type_name: &str, original: &str) -> String {
    format!("{value}::{type_name}::text COLLATE \"C\" <> {original}")
}

/// The words of Postgres, for a text that it would shorten without them.
fn too_long(target: &Target) -> String {
    literal(&format!("value too long for type {}", target.type_name))
}

fn takes_anything(type_name: &str) -> bool {
    matches!(type_name, "text" | "character varying")
}

impl Import {
    /// Adds the values that Postgres cannot read to the problems of the file.
    pub(super) async fn check(&self, client: &Client, rows: &mut Rows) -> Result<(), ImportFail> {
        let targets = (1..).zip(&rows.targets).map(|(n, target)| (format!("c{n}"), target));
        let mut targets: Vec<(String, &Target)> =
            targets.filter(|(_, target)| !takes_anything(&target.type_name)).collect();
        if targets.is_empty() {
            return Ok(());
        }
        // The mistakes of one row are listed in the order of the file.
        targets.sort_by_key(|(_, target)| target.place);
        let found = match self.check_quickly(client, &targets).await? {
            Some(found) => found,
            None => {
                let functions: String =
                    targets.iter().map(|(column, target)| slow_function(column, target)).collect();
                self.step(client.batch_execute(&functions)).await?;
                let checks: Vec<Check> =
                    targets.iter().map(|(column, _)| Check::slow(column)).collect();
                self.find(client, &targets, &checks).await?
            }
        };
        let (count, first) = found;
        let problems = &mut rows.problems;
        problems.rows += count;
        problems.first.extend(first);
        problems.first.sort_by_key(|problem| problem.row);
        problems.first.truncate(MAX_PROBLEMS);
        Ok(())
    }

    /// Returns nothing when this Postgres cannot do it, or not for one of the types.
    async fn check_quickly(
        &self,
        client: &Client,
        targets: &[(String, &Target)],
    ) -> Result<Option<(u64, Vec<Problem>)>, ImportFail> {
        let sql = "SELECT FROM pg_catalog.pg_proc WHERE proname = 'pg_input_is_valid'
                   AND pronamespace = 'pg_catalog'::pg_catalog.regnamespace";
        if self.step(client.query_typed(sql, &[])).await?.is_empty() {
            return Ok(None);
        }
        let checks: Vec<Check> =
            targets.iter().map(|(column, target)| Check::quick(column, target)).collect();
        self.step(client.batch_execute(&format!("SAVEPOINT {SAVEPOINT}"))).await?;
        match self.find(client, targets, &checks).await {
            Err(ImportFail::Pg(fail))
                if fail.kind == FailKind::Sql && !fail.is(&SqlState::QUERY_CANCELED) =>
            {
                let undo = format!("ROLLBACK TO SAVEPOINT {SAVEPOINT}");
                self.step(client.batch_execute(&undo)).await?;
                Ok(None)
            }
            found => found.map(Some),
        }
    }

    /// Counts the invalid rows, and describes the first mistakes.
    async fn find(
        &self,
        client: &Client,
        targets: &[(String, &Target)],
        checks: &[Check],
    ) -> Result<(u64, Vec<Problem>), ImportFail> {
        let invalid = checks.iter().map(|check| check.invalid.as_str());
        let invalid = invalid.collect::<Vec<_>>().join(" OR ");
        let sql = format!("SELECT count(*) FROM {STAGE} WHERE {invalid}");
        let counted = self.step(client.query_typed(&sql, &[])).await?;
        let count: i64 = counted.first().map(|row| row.try_get(0)).transpose()?.unwrap_or(0);
        if count == 0 {
            return Ok((0, Vec::new()));
        }
        let messages =
            (0..).zip(checks).map(|(i, check): (i32, _)| format!("({i}, {})", check.message));
        let messages = messages.collect::<Vec<_>>().join(", ");
        // One character more than is kept shows that a message was longer.
        let length = MAX_MESSAGE + 1;
        let sql = format!(
            "SELECT \"row\", line, i, pg_catalog.left(message, {length})
             FROM {STAGE} CROSS JOIN LATERAL (VALUES {messages}) AS found(i, message)
             WHERE ({invalid}) AND message IS NOT NULL
             LIMIT {MAX_PROBLEMS}"
        );
        let mut problems = Vec::new();
        for found in self.step(client.query_typed(&sql, &[])).await? {
            let (row, line): (i64, i64) = (found.try_get(0)?, found.try_get(1)?);
            let target = usize::try_from(found.try_get::<_, i32>(2)?).ok();
            let target = target.and_then(|i| targets.get(i));
            problems.push(Problem {
                row: row.unsigned_abs(),
                line: line.unsigned_abs(),
                column: target.map(|(_, target)| target.from.clone()),
                message: shorten(found.try_get(3)?),
            });
        }
        Ok((count.unsigned_abs(), problems))
    }
}
