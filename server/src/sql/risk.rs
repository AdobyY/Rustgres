//! Finds statements that can destroy a lot of data at once.

use super::{Scanner, Token};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Risk {
    Drop,
    Truncate,
    /// `DELETE` without `WHERE`.
    Delete,
    /// `UPDATE` without `WHERE`.
    Update,
}

pub fn risk(text: &str) -> Option<Risk> {
    let mut found = None;
    let mut analyzes = false;
    // The words of each open bracket, from the outside in.
    let mut open: Vec<Vec<String>> = vec![Vec::new()];
    for (token, ..) in (Scanner { text, at: 0 }) {
        match token {
            Token::Symbol('(') => open.push(Vec::new()),
            Token::Symbol(')') if open.len() > 1 => {
                found = found.or(open.pop().and_then(|words| unlimited(&words)));
            }
            Token::Word(word) => {
                analyzes |= word == "analyze" || word == "analyse";
                open.last_mut()?.push(word);
            }
            _ => {}
        }
    }
    let words = &open[0];
    match words.first().map(String::as_str)? {
        "drop" => Some(Risk::Drop),
        "truncate" => Some(Risk::Truncate),
        "alter" => drops_a_part(words).then_some(Risk::Drop),
        // It only stores the statements inside it.
        "create" => None,
        // It runs the statement only to measure it.
        "explain" if !analyzes => None,
        _ => found.or_else(|| open.iter().find_map(|words| unlimited(words))),
    }
}

/// Whether `ALTER` removes something that holds data, and not only a rule about it.
fn drops_a_part(words: &[String]) -> bool {
    let rules = ["not", "default", "expression", "identity", "constraint"];
    let next = |i: usize| words.get(i + 1).is_some_and(|word| rules.contains(&word.as_str()));
    words.iter().enumerate().any(|(i, word)| word == "drop" && !next(i))
}

/// Finds `DELETE` or `UPDATE` without a `WHERE` of its own.
fn unlimited(words: &[String]) -> Option<Risk> {
    if !["delete", "update", "with", "explain"].contains(&words.first()?.as_str()) {
        return None;
    }
    // As in `FOR UPDATE`, `ON CONFLICT DO UPDATE` and `WHEN MATCHED THEN DELETE`.
    let part_of_another = ["for", "do", "key", "then", "on"];
    let at = words.iter().enumerate().position(|(i, word)| {
        (word == "delete" || word == "update")
            && (i == 0 || !part_of_another.contains(&words[i - 1].as_str()))
    })?;
    if words[at..].iter().any(|word| word == "where") {
        return None;
    }
    Some(if words[at] == "delete" { Risk::Delete } else { Risk::Update })
}
