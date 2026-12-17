//! `BelongsToThrough` relations for [laravel-rust](https://docs.rs/laravel-rust) models, across any
//! number of intermediate models, ported from
//! [`staudenmeir/belongs-to-through`](https://github.com/staudenmeir/belongs-to-through).
//!
//! The relation is the inverse of a has-many-through relation: where
//! `Country` → has many → `User` → has many → `Post`, a post belongs to a country through its
//! user.
//!
//! ```no_run
//! use laravel::model::model;
//! use laravel_belongs_to_through::{BelongsToThrough, belongs_to_through, through};
//!
//! #[model]
//! pub struct Country {
//!     pub id: i64,
//! }
//!
//! #[model]
//! pub struct User {
//!     pub id: i64,
//!     pub country_id: i64,
//! }
//!
//! #[model]
//! pub struct Post {
//!     pub id: i64,
//!     pub user_id: i64,
//! }
//!
//! #[model]
//! pub struct Comment {
//!     pub id: i64,
//!     pub post_id: i64,
//! }
//!
//! impl Comment {
//!     /// `Comment` → belongs to → `Post` → belongs to → `User` → belongs to → `Country`.
//!     pub fn country() -> BelongsToThrough<Comment, Country> {
//!         // From the related model to the parent, as in the PHP package.
//!         belongs_to_through(Country::query, [through::<User>(), through::<Post>()])
//!     }
//! }
//!
//! # async fn example() -> laravel::Result<()> {
//! let comment = Comment::query().first_or_fail().await?;
//! let country: Option<Country> = Comment::country().get(&comment).await?;
//!
//! let comments = Comment::query().get().await?;
//! let countries: Vec<Option<Country>> = Comment::country().eager_load(&comments).await?;
//!
//! let with_country = Comment::query().filter(Comment::country().exists()?).get().await?;
//! # Ok(()) }
//! ```
//!
//! The first argument is the related model's `query` function, which `#[model]` generates, as the
//! PHP package's `Country::class`.
//!
//! laravel-rust keeps its relation registry (`with`, `with_where`, `has`, `load`, `load_where`) to
//! the relations that `#[model]` generates, so this relation loads through its own methods:
//! [`get`](BelongsToThrough::get), [`eager_load`](BelongsToThrough::eager_load),
//! [`eager_load_with`](BelongsToThrough::eager_load_with) and
//! [`exists`](BelongsToThrough::exists).

mod key;
mod relation;
mod through;

pub use crate::relation::{BelongsToThrough, IntoPath, THROUGH_KEY, belongs_to_through};
pub use crate::through::{Through, through};
