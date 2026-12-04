//! Matching related models to their parents by the value of the parent's foreign key.
//!
//! The foreign key's Rust type is only known as a [`Value`], and the through key comes back from
//! the database, so both sides are read into a [`Key`] that compares integers of any width and
//! sign, texts, UUIDs and ULIDs.

use std::fmt::Display;

use laravel::db::{Builder, Decode, Value};
use laravel::model::Model;

/// A foreign key's value, comparable across integer widths and signs.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Key {
    Integer(i128),
    Text(String),
}

/// How the database returns a foreign key's value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Signed,
    Unsigned,
    Text,
    Uuid,
    Ulid,
}

/// The key that `value` holds and how to read it back, or `None` for SQL NULL.
///
/// # Errors
///
/// Returns an error for a type that can't be a key, such as a float or a date.
pub(crate) fn key_of(value: &Value<'_>, column: &str) -> laravel::Result<Option<(Key, Kind)>> {
    Ok(match value {
        Value::SmallInteger(value) => value.map(|value| (Key::Integer(value.into()), Kind::Signed)),
        Value::Integer(value) => value.map(|value| (Key::Integer(value.into()), Kind::Signed)),
        Value::BigInteger(value) => value.map(|value| (Key::Integer(value.into()), Kind::Signed)),
        Value::UnsignedInteger(value) => {
            value.map(|value| (Key::Integer(value.into()), Kind::Unsigned))
        }
        Value::Text(value) => value
            .as_ref()
            .map(|value| (Key::Text(value.to_string()), Kind::Text)),
        Value::Uuid(value) => value.map(|value| (Key::Text(value.to_string()), Kind::Uuid)),
        Value::Ulid(value) => value.map(|value| (Key::Text(value.to_string()), Kind::Ulid)),
        _ => {
            return Err(laravel::Error::msg(format!(
                "the foreign key `{column}` of a belongs-to-through relation must be an integer, a \
                 string, a UUID or a ULID"
            )));
        }
    })
}

/// Runs `query`, which selects a through key and then the related model's key, and returns its
/// rows with the through key read as `kind`.
pub(crate) async fn pairs<N: Model>(
    query: Builder,
    kind: Kind,
) -> laravel::Result<Vec<(Option<Key>, N::Key)>> {
    match kind {
        Kind::Signed => read::<i64, N>(query, |value| Key::Integer(value.into())).await,
        Kind::Unsigned => read::<u64, N>(query, |value| Key::Integer(value.into())).await,
        Kind::Text => read::<String, N>(query, Key::Text).await,
        Kind::Uuid => read::<laravel::str::Uuid, N>(query, text).await,
        Kind::Ulid => read::<laravel::str::Ulid, N>(query, text).await,
    }
}

fn text(value: impl Display) -> Key {
    Key::Text(value.to_string())
}

async fn read<T: Decode + Send + 'static, N: Model>(
    query: Builder,
    key: impl Fn(T) -> Key,
) -> laravel::Result<Vec<(Option<Key>, N::Key)>> {
    let rows = query.get::<(Option<T>, N::Key)>().await?;
    Ok(rows
        .into_iter()
        .map(|(through, related)| (through.map(&key), related))
        .collect())
}
