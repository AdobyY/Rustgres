//! Hides passwords in SQL text before it is stored.
//!
//! It knows the places where Postgres expects one: after the word `password`, and inside
//! connection strings. A secret passed any other way, such as a value in an `INSERT`, looks like
//! every other value and stays.

use super::{Scanner, Token};

const MASK: &str = "***";
const WORD: &str = "password";

/// Returns the masked text, and the secrets that were in it.
pub fn mask_secrets(sql: &str) -> (String, Vec<String>) {
    let mut secrets = Vec::new();
    let masked = mask_code(sql, &mut secrets);
    (mask_addresses(&masked, &mut secrets), secrets)
}

fn mask_code(sql: &str, secrets: &mut Vec<String>) -> String {
    let mut masked = String::with_capacity(sql.len());
    let mut copied = 0;
    let mut expected = false;
    for (token, start, end) in (Scanner { text: sql, at: 0 }) {
        let raw = &sql[start..end];
        if let Some((open, body, close)) = constant(raw) {
            masked.push_str(&sql[copied..start]);
            copied = end;
            if expected {
                keep(secrets, &body.replace("''", "'"));
                masked.push_str(&format!("'{MASK}'"));
            } else {
                // Text between dollar signs with statements in it is code, such as a function.
                let inner = match open.starts_with('$') && body.contains(';') {
                    true => mask_code(body, secrets),
                    false => mask_text(body, secrets),
                };
                masked.extend([open, &inner, close]);
            }
        }
        expected = match token {
            Token::Word(word) => word == WORD,
            Token::Other => raw.trim_matches('"').eq_ignore_ascii_case(WORD),
            Token::Symbol('=' | ':') => expected,
            Token::Symbol(_) => false,
        };
    }
    masked + &sql[copied..]
}

/// Splits a text constant into its opening quote, its content and its closing quote.
fn constant(raw: &str) -> Option<(&str, &str, &str)> {
    let open = match raw.as_bytes().first()? {
        b'\'' => 1,
        b'$' => raw[1..].find('$')? + 2,
        b'e' | b'E' if raw[1..].starts_with('\'') => 2,
        _ => return None,
    };
    let rest = &raw[open..];
    // The closing quote is missing when the text was cut off.
    let quote = if raw.starts_with('$') { &raw[..open] } else { "'" };
    let close = rest.strip_suffix(quote).map_or(rest.len(), str::len);
    Some((&raw[..open], &rest[..close], &rest[close..]))
}

/// Hides `password=x` and `password 'x'` inside a text constant.
fn mask_text(text: &str, secrets: &mut Vec<String>) -> String {
    let mut masked = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.to_ascii_lowercase().find(WORD) {
        let after = at + WORD.len();
        let name_end = rest[after..].trim_start();
        let assigned = name_end.strip_prefix('=').map(str::trim_start);
        let value = assigned.unwrap_or(name_end);
        let start = rest.len() - value.len();
        // Quotes inside a constant are doubled or escaped.
        let quote = ["''", "\\'", "'", "\""].into_iter().find(|quote| value.starts_with(quote));
        let (from, to) = match quote {
            Some(quote) => {
                let from = start + quote.len();
                (from, from + rest[from..].find(quote).unwrap_or(rest.len() - from))
            }
            None if assigned.is_some() => {
                let ends = |c: char| c.is_whitespace() || "'\"&;)".contains(c);
                (start, start + value.find(ends).unwrap_or(value.len()))
            }
            None => (after, after),
        };
        masked.push_str(&rest[..from]);
        if from < to {
            keep(secrets, &rest[from..to]);
            masked.push_str(MASK);
        }
        rest = &rest[to..];
    }
    masked + rest
}

/// Hides the password in addresses such as `postgres://user:password@host`.
fn mask_addresses(text: &str, secrets: &mut Vec<String>) -> String {
    let mut masked = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("://") {
        let start = at + 3;
        let ends = |c: char| c.is_whitespace() || "/'\"".contains(c);
        let end = start + rest[start..].find(ends).unwrap_or(rest.len() - start);
        let login = rest[start..end].rfind('@').map(|i| &rest[start..start + i]);
        match login.and_then(|login| login.split_once(':')) {
            Some((user, password)) if !password.is_empty() => {
                keep(secrets, password);
                masked.push_str(&rest[..start + user.len() + 1]);
                masked.push_str(MASK);
                rest = &rest[start + user.len() + 1 + password.len()..];
            }
            _ => {
                masked.push_str(&rest[..end]);
                rest = &rest[end..];
            }
        }
    }
    masked + rest
}

fn keep(secrets: &mut Vec<String>, secret: &str) {
    if !secret.is_empty() && secret != MASK {
        secrets.push(secret.to_owned());
    }
}
