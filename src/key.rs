//! Matching related models to their parents by the value of the parent's foreign key.
//!
//! The foreign key's Rust type is only known as a [`Value`], and the through key comes back from
//! the database, so both sides are read into a [`Key`] that compares integers of any width and
//! sign, texts, UUIDs and ULIDs.

use laravel::db::{Builder, Decode, FromRow, Row, Value};
use laravel::model::Model;
use laravel::str::{Ulid, Uuid};

/// A foreign key's value, comparable across integer widths and signs.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Key {
    Integer(i128),
    Text(String),
    Uuid(Uuid),
    Ulid(Ulid),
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
        Value::Uuid(value) => value.map(|value| (Key::Uuid(value), Kind::Uuid)),
        Value::Ulid(value) => value.map(|value| (Key::Ulid(value), Kind::Ulid)),
        _ => {
            return Err(laravel::Error::msg(format!(
                "the foreign key `{column}` of a belongs-to-through relation must be an integer, a \
                 string, a UUID or a ULID"
            )));
        }
    })
}

/// The column alias of the related model's key in the eager-loading query.
pub(crate) const RELATED_KEY: &str = "laravel_related_key";

/// Runs `query`, which selects the through key as [`THROUGH_KEY`](crate::THROUGH_KEY) and the
/// related model's key as [`RELATED_KEY`] among other columns, and returns its rows with the
/// through key read as `kind`.
pub(crate) async fn pairs<N: Model>(
    query: Builder,
    kind: Kind,
) -> laravel::Result<Vec<(Option<Key>, N::Key)>> {
    match kind {
        Kind::Signed => read::<i64, N>(query, |value| Key::Integer(value.into())).await,
        Kind::Unsigned => read::<u64, N>(query, |value| Key::Integer(value.into())).await,
        Kind::Text => read::<String, N>(query, Key::Text).await,
        Kind::Uuid => read::<Uuid, N>(query, Key::Uuid).await,
        Kind::Ulid => read::<Ulid, N>(query, Key::Ulid).await,
    }
}

async fn read<T: Decode + Send + 'static, N: Model>(
    query: Builder,
    key: impl Fn(T) -> Key,
) -> laravel::Result<Vec<(Option<Key>, N::Key)>> {
    let rows = query.get::<Pair<T, N::Key>>().await?;
    Ok(rows
        .into_iter()
        .map(|Pair(through, related)| (through.map(&key), related))
        .collect())
}

/// A through key and a related key, read by their column aliases, so the row may hold the related
/// model's other columns too.
struct Pair<T, K>(Option<T>, K);

impl<T: Decode, K: Decode> FromRow for Pair<T, K> {
    fn from_row(row: &Row) -> laravel::Result<Self> {
        Ok(Self(
            row.try_get(crate::THROUGH_KEY)?,
            row.try_get(RELATED_KEY)?,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_identifiers_keep_their_identity_across_display_formats() {
        let upper: Ulid = "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap();
        let lower: Ulid = "01arz3ndektsv4rrffq69g5fav".parse().unwrap();
        assert_eq!(
            key_of(&Value::Ulid(Some(upper)), "id").unwrap(),
            Some((Key::Ulid(lower), Kind::Ulid))
        );
        let uuid = laravel::str::uuid();
        assert_eq!(
            key_of(&Value::Uuid(Some(uuid)), "id").unwrap(),
            Some((Key::Uuid(uuid), Kind::Uuid))
        );
        assert_eq!(key_of(&Value::Ulid(None), "id").unwrap(), None);
        assert_ne!(
            key_of(&Value::Text(Some("ABC".into())), "id").unwrap(),
            key_of(&Value::Text(Some("abc".into())), "id").unwrap()
        );
    }
}
