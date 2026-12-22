//! Sorts and filters the result of a query by running it again inside another one.

use super::{ddl::literal, edit::quote};
use serde::Deserialize;

/// Columns are given by position, counted from 0, because names can repeat.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Refinement {
    pub sort: Vec<SortBy>,
    /// A row must pass all of them.
    pub filters: Vec<Filter>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SortBy {
    pub column: usize,
    #[serde(default)]
    pub descending: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Filter {
    pub column: usize,
    pub op: Op,
    /// Not needed to look for NULL.
    pub value: Option<String>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Op {
    Contains,
    StartsWith,
    Equals,
    NotEquals,
    Less,
    AtMost,
    Greater,
    AtLeast,
    IsNull,
    IsNotNull,
}

impl Filter {
    fn condition(&self) -> String {
        let column = alias(self.column);
        let value = literal(self.value.as_deref().unwrap_or_default());
        // Text is searched as it is shown, whatever the column's type.
        let found = |test: &str| {
            format!(
                "pg_catalog.strpos(pg_catalog.lower({column}::text), pg_catalog.lower({value})) \
                 {test}"
            )
        };
        match self.op {
            Op::Contains => found("> 0"),
            Op::StartsWith => found("= 1"),
            Op::Equals => format!("{column} = {value}"),
            Op::NotEquals => format!("{column} IS DISTINCT FROM {value}"),
            Op::Less => format!("{column} < {value}"),
            Op::AtMost => format!("{column} <= {value}"),
            Op::Greater => format!("{column} > {value}"),
            Op::AtLeast => format!("{column} >= {value}"),
            Op::IsNull => format!("{column} IS NULL"),
            Op::IsNotNull => format!("{column} IS NOT NULL"),
        }
    }
}

fn alias(column: usize) -> String {
    format!("c{column}")
}

impl Refinement {
    /// `names` are the columns of `query`, which the new query returns as they are.
    pub(super) fn query(&self, query: &str, names: &[&str]) -> Result<String, String> {
        if names.is_empty() {
            return Err("The result has no columns.".into());
        }
        let used = self.sort.iter().map(|sort| sort.column);
        let mut used = used.chain(self.filters.iter().map(|filter| filter.column));
        if used.any(|column| column >= names.len()) {
            return Err("The result has no such column.".into());
        }
        let columns: Vec<String> = names
            .iter()
            .enumerate()
            .map(|(i, name)| format!("{} AS {}", alias(i), quote(name)))
            .collect();
        let aliases: Vec<String> = (0..names.len()).map(alias).collect();
        // The line break ends a trailing comment.
        let mut sql = format!(
            "SELECT {} FROM (\n{query}\n) AS q({})",
            columns.join(", "),
            aliases.join(", ")
        );
        if !self.filters.is_empty() {
            let conditions: Vec<String> = self.filters.iter().map(Filter::condition).collect();
            sql.push_str(&format!(" WHERE {}", conditions.join(" AND ")));
        }
        if !self.sort.is_empty() {
            let order = |sort: &SortBy| {
                let direction = if sort.descending { "DESC" } else { "ASC" };
                // The alias inside, not the name outside, which may repeat.
                format!("q.{} {direction} NULLS LAST", alias(sort.column))
            };
            let order: Vec<String> = self.sort.iter().map(order).collect();
            sql.push_str(&format!(" ORDER BY {}", order.join(", ")));
        }
        Ok(sql)
    }
}
