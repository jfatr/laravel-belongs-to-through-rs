# laravel-belongs-to-through

`BelongsToThrough` relations for [laravel-rust](https://docs.rs/laravel-rust) models, ported from
[`staudenmeir/belongs-to-through`](https://github.com/staudenmeir/belongs-to-through).

The relation is the inverse of a has-many-through relation, with any number of intermediate models.
Where `Country` → has many → `User` → has many → `Post`, a post belongs to a country through its user,
and `Comment` → belongs to → `Post` → belongs to → `User` → belongs to → `Country` goes one model
deeper.

```toml
[dependencies]
laravel = { package = "laravel-rust", version = "0.7", features = ["database-sqlite"] }
laravel-belongs-to-through-rs = "0.5"
```

For Laravel Rust 0.5 applications, keep `laravel-belongs-to-through-rs` on the 0.4.x series.

Requires Rust 1.99 and laravel-rust 0.7. The dependency on laravel-rust is a caret requirement, so it
combines with any 0.7.x application; applications on laravel-rust 0.4 stay on version 0.3 of this
crate, and those on laravel-rust 0.3 on version 0.2. Its `database-sqlite` feature is on by default and
turns on laravel-rust's SQLite driver in the application too, as Cargo features add up. An application
on PostgreSQL or MySQL turns it off and picks its driver on its own `laravel` dependency:

```toml
laravel-belongs-to-through-rs = { version = "0.5", default-features = false }
```

## Example

```rust,ignore
use laravel::model::model;
use laravel_belongs_to_through::{BelongsToThrough, belongs_to_through, through};

#[model]
pub struct Comment {
    pub id: i64,
    pub post_id: i64,
}

impl Comment {
    pub fn country() -> BelongsToThrough<Comment, Country> {
        // The related model's query, then the intermediate models from the related model to the
        // parent, as `$this->belongsToThrough(Country::class, [User::class, Post::class])`.
        belongs_to_through(Country::query, [through::<User>(), through::<Post>()])
    }
}

// Lazy loading: `$comment->country`.
let country: Option<Country> = Comment::country().get(&comment).await?;

// Clauses on the relation query: `$comment->country()->where(...)->first()`.
let country = Comment::country().query(&comment)?.filter(Country::active.eq(true)).first().await?;

// Eager loading: `Comment::with('country')->get()`. One entry per comment, in order.
let comments = Comment::query().get().await?;
let countries: Vec<Option<Country>> = Comment::country().eager_load(&comments).await?;
let countries = Comment::country()
    .eager_load_with(&comments, |query| query.filter(Country::active.eq(true)))
    .await?;

// Existence: `has`, `doesntHave`, `whereHas`.
let with_country = Comment::query().filter(Comment::country().exists()?).get().await?;
let without = Comment::query().filter(!Comment::country().exists()?).get().await?;
let in_spain = Comment::query()
    .filter(Comment::country().exists_where(Country::code.eq("ES"))?)
    .get()
    .await?;
```

laravel-rust keeps `with`, `with_where`, `has`, `load` and `load_where` to the relations that `#[model]`
generates, so the relation loads through its own methods (`get`, `eager_load`, `eager_load_with`,
`exists`) rather than through those.

### Custom foreign keys

By default, each model refers to its predecessor through the predecessor's singular table and `_id`
(`users.country_id`, `posts.user_id`, `comments.post_id`). Name another column with
`Through::foreign_key` (the PHP package's `[User::class, 'custom_user_id']`) or with
`foreign_key_lookup` (its `foreignKeyLookup`). Both name the column that refers to the given model, on
the model after it. `foreign_key_lookup` goes by table and wins; `Through::foreign_key` applies to its
own model only:

```rust,ignore
belongs_to_through(
    Country::query,
    [through::<User>().foreign_key("custom_user_id"), through::<Post>()],
)
.foreign_key_lookup::<Post>("custom_post_id") // comments.custom_post_id refers to posts
```

`prefix("custom_")` prefixes the parent's foreign key only, as the PHP package's `$prefix`:
`comments.custom_post_id`.

### Custom local keys

`local_key_lookup` names the column that the foreign key refers to, instead of the model's key. With
`VendorCustomerAddress` holding `vendor_customer_id` and `customer_address_id`:

```rust,ignore
impl CustomerAddress {
    pub fn vendor_customer() -> BelongsToThrough<CustomerAddress, VendorCustomer> {
        belongs_to_through(VendorCustomer::query, through::<VendorCustomerAddress>())
            .foreign_key_lookup::<VendorCustomerAddress>("id")
            .local_key_lookup::<VendorCustomerAddress>("customer_address_id")
    }
}
```

### Table aliases

When the path holds the same table twice, alias the intermediate model:

```rust,ignore
impl Comment {
    pub fn grandparent() -> BelongsToThrough<Comment, Comment> {
        belongs_to_through(Comment::query, through::<Comment>().alias("alias"))
            .foreign_key_lookup::<Comment>("parent_id")
    }
}
```

### Soft deleting

laravel-rust models have no `SoftDeletes` trait, so mark a soft-deleting intermediate model on the
path. Its soft-deleted rows are then left out, unless `with_trashed` names their column:

```rust,ignore
belongs_to_through(Country::query, [through::<User>().soft_deletes(), through::<Post>()])
    .with_trashed(["users.deleted_at"])
```

`soft_deletes_column("removed_at")` uses another column. With an alias, the column is qualified with
it (`authors.deleted_at`).

### Constraints

`constrain` adds clauses to every query of the relation (lazy, eager and existence), as constraints
chained in the PHP package's relation method. The intermediate tables are joined, so a clause may
filter by their columns: `.constrain(|query| query.filter(col("users.active").eq(true)))`.

## How it works

`Comment::country().get(&comment)` runs one query:

```sql
select countries.* from countries
inner join users on users.country_id = countries.id
inner join posts on posts.user_id = users.id
where users.deleted_at is null and posts.id = ?   -- the comment's post_id
```

- `eager_load` collects the parents' distinct foreign keys and runs two queries per 1000 of them,
  `posts.id in (...)`: one reads the related rows with the through key and related key added (as the
  PHP package's `countries.*, posts.id as laravel_through_key`), the other the related
  models through the model query (so its select, connection and eager loads apply). Each parent then
  gets a clone of its related model. The PHP package reads both in one query, with
  `laravel_through_key` added to the related select, which laravel-rust's model queries don't allow.
- `exists` is a correlated `exists (...)` subquery on the parent's foreign key. When the parent's table
  also takes part in the related query, as in `grandparent`, the related query runs as a derived table
  (`laravel_reserved_0`), so its table doesn't hide the parent's.
- Foreign keys match across integer widths and signs, and as text, UUIDs or ULIDs. A NULL foreign key
  reads the rows whose local key `is null`, as the PHP package's `where(local, '=', null)`; eager
  loading binds only the non-NULL keys.
- A text given to `similar_to` or `cosine_distance` (laravel-rust's `ai` feature) works on `query(..)?`,
  in `eager_load_with`, in `exists_where` and in `constrain`. laravel-rust embeds it when the query runs,
  on the databases whose vectors it supports.
- Every query of the relation is a `select`. laravel-rust 0.5 runs one again when its connection drops,
  which changes nothing in the database. It doesn't repeat cursors or queries inside a transaction:
  those return the error.

## Compared with belongs-to-through (PHP)

| Feature | PHP | This crate |
| --- | --- | --- |
| Any number of intermediate models | ✓ | ✓ `[through::<User>(), through::<Post>()]` |
| Related model | `Country::class` | `Country::query` (laravel-rust has no generic `Model::query()`) |
| Lazy loading (`$comment->country`) | ✓ | ✓ `get(&comment)` → `Option<Country>` |
| Relation query with clauses (`$comment->country()->where(...)`) | ✓ | ✓ `query(&comment)?` → `Builder<Country>` |
| Eager loading (`with`, `load`) | ✓ | ✓ `eager_load(&comments)` → `Vec<Option<Country>>`, not through `with`/`load` |
| Eager-loading constraints (`with(['country' => fn ...])`) | ✓ | ✓ `eager_load_with` |
| Existence (`has`, `doesntHave`, `whereHas`) | ✓ | ✓ `exists()?`, `!exists()?`, `exists_where(..)?` as conditions, not through `has` |
| Existence of a relation to the parent's own table | compares the inner table with itself | ✓ through a derived table; a `limit`/`offset` in `constrain` applies to all related rows there, not per parent |
| Custom foreign keys (`[Model, 'fk']`, `foreignKeyLookup`) | ✓ | ✓ `Through::foreign_key`, `foreign_key_lookup::<M>` |
| Custom local keys (`localKeyLookup`) | ✓ | ✓ `local_key_lookup::<M>` |
| Foreign key prefix (`$prefix`) | ✓ | ✓ `prefix` |
| Table aliases (`Model::class.' as alias'`, `HasTableAlias`) | ✓ | ✓ `Through::alias` |
| Inline foreign key on an aliased model (`['Comment as alias', 'parent_id']`) | ignored (keyed by `table as alias`, looked up by table) | applies to that model only; `foreign_key_lookup` still goes by table |
| Soft-deleted intermediate models left out | ✓ (from `SoftDeletes`) | ✓ when the path marks them: `Through::soft_deletes` |
| `withTrashed('users.deleted_at')` | ✓ | ✓ `with_trashed(["users.deleted_at"])` |
| `withTrashed()` on the related model | ✓ | — (laravel-rust models have no soft-delete scope: the related model is always read) |
| `withDefault()` | ✓ | — (`get` returns `Option`; use `unwrap_or_else`) |
| `getThroughParents`, `getFirstForeignKeyName`, `getQualifiedFirstLocalKeyName` | ✓ | ✓ `through_parents`, `first_foreign_key_name`, `qualified_first_local_key_name` |
| Connection of the related query | the parent's connection when the related model names none (`newRelatedInstance`), as laravel-rust's `#[model]` relations do | always the related model's own query (`Country::query`: its `#[model]` connection or the default). A parent model's declared connection isn't applied, and the connection a parent was read from is only reachable through a `#[doc(hidden)]` item |
| Eager loading in one query | ✓ (`laravel_through_key` select) | two queries per 1000 parent keys |
| Key query of eager loading and self-relation `exists` | `related.*, local as laravel_through_key` | the same projection, so a `group_by` in the constraints that doesn't cover the related columns fails, and a related column named `laravel_through_key` collides, as in PHP; eager loading reads the related rows twice (once for the keys, once as models) |
| `withCount`, `withSum`, ... | through Laravel | — (laravel-rust's aggregates only take `#[model]` relations) |
| IDE helper hook (`barryvdh/laravel-ide-helper`) | ✓ | — (not needed in Rust) |
| A missing parent foreign key column | SQL error | `laravel::Error` before any query |

## Development

`scripts/check` runs every check a change must pass: formatting, clippy with `-D warnings`, the
integration tests (in-memory SQLite), doctests and docs. The PostgreSQL and MySQL tests run the same
scenarios against a server, with a test that drops the connection during the relation's queries; see
the header of `tests/postgres.rs` and `tests/mysql.rs`. PostgreSQL needs the pgvector extension. See
[`AGENTS.md`](AGENTS.md) for the conventions.
