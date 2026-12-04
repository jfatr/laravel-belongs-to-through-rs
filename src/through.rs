//! The intermediate models of a relation.

use laravel::model::Model;

/// An intermediate model of a [`BelongsToThrough`](crate::BelongsToThrough) relation, which
/// [`through`] builds.
///
/// It records the model's table and key from [`Model::META`], and optionally a table alias, the
/// column that refers to this model on the next model in the path, and the column that marks its
/// soft-deleted rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Through {
    pub(crate) model: &'static str,
    pub(crate) table: &'static str,
    pub(crate) key: &'static str,
    pub(crate) alias: Option<String>,
    pub(crate) foreign_key: Option<String>,
    pub(crate) deleted_at: Option<String>,
}

/// Returns the intermediate model `M` of a [`BelongsToThrough`](crate::BelongsToThrough)
/// relation, as the PHP package's `User::class` in `belongsToThrough(Country::class, User::class)`.
///
/// ```
/// # use laravel::model::model;
/// use laravel_belongs_to_through::through;
///
/// # #[model] pub struct User { pub id: i64, pub country_id: i64 }
/// let users = through::<User>();
/// assert_eq!(users.table(), "users");
/// assert_eq!(users.qualifier(), "users");
/// ```
#[must_use]
pub fn through<M: Model>() -> Through {
    Through {
        model: M::META.name,
        table: M::META.table,
        key: M::META.key.name(),
        alias: None,
        foreign_key: None,
        deleted_at: None,
    }
}

impl Through {
    /// Joins the model's table under `alias`, as the PHP package's `Comment::class.' as alias'`
    /// together with its `HasTableAlias` trait.
    ///
    /// Give an alias when the path holds the same table twice, such as a comment's grandparent
    /// comment. Every column of this model is then qualified with the alias, including its
    /// soft-delete column.
    #[must_use]
    pub fn alias(mut self, alias: impl Into<String>) -> Self {
        self.alias = Some(alias.into());
        self
    }

    /// Names the column that refers to this model, as the PHP package's
    /// `[User::class, 'custom_user_id']`.
    ///
    /// The column lives on the next model in the path from the related model to the parent: the
    /// parent itself for the last intermediate model. Without it, the column is this model's
    /// singular table name followed by `_id`, such as `user_id`.
    /// [`foreign_key_lookup`](crate::BelongsToThrough::foreign_key_lookup) for the same table wins
    /// over it.
    ///
    /// The column applies to this model only, also when it is aliased, and not to another model of
    /// the same table in the path. The PHP package keys it by `table as alias` and looks it up by
    /// table, so it ignores the column of an aliased model.
    #[must_use]
    pub fn foreign_key(mut self, column: impl Into<String>) -> Self {
        self.foreign_key = Some(column.into());
        self
    }

    /// Marks the model as soft-deleting, with its rows deleted when `deleted_at` isn't NULL, as
    /// the PHP package does for a model with Laravel's `SoftDeletes` trait.
    ///
    /// The relation then skips the rows whose intermediate model is soft-deleted, unless
    /// [`with_trashed`](crate::BelongsToThrough::with_trashed) names the column.
    #[must_use]
    pub fn soft_deletes(self) -> Self {
        self.soft_deletes_column("deleted_at")
    }

    /// [`soft_deletes`](Self::soft_deletes) with another column than `deleted_at`, as Laravel's
    /// `DELETED_AT` constant.
    #[must_use]
    pub fn soft_deletes_column(mut self, column: impl Into<String>) -> Self {
        self.deleted_at = Some(column.into());
        self
    }

    /// The name of the model's struct, such as `User`.
    #[must_use]
    pub fn model(&self) -> &'static str {
        self.model
    }

    /// The model's table, without its alias.
    #[must_use]
    pub fn table(&self) -> &'static str {
        self.table
    }

    /// The model's table alias, if [`alias`](Self::alias) gave one.
    #[must_use]
    pub fn table_alias(&self) -> Option<&str> {
        self.alias.as_deref()
    }

    /// The name that qualifies the model's columns in the query: its alias, or else its table.
    #[must_use]
    pub fn qualifier(&self) -> &str {
        self.alias.as_deref().unwrap_or(self.table)
    }

    /// The model's soft-delete column, qualified, if [`soft_deletes`](Self::soft_deletes) marked
    /// the model, such as `users.deleted_at`. This is the name that
    /// [`with_trashed`](crate::BelongsToThrough::with_trashed) takes.
    #[must_use]
    pub fn qualified_deleted_at_column(&self) -> Option<String> {
        self.deleted_at
            .as_deref()
            .map(|column| self.qualify(column))
    }

    /// `column` of this model, qualified with its alias or table.
    pub(crate) fn qualify(&self, column: &str) -> String {
        format!("{}.{column}", self.qualifier())
    }

    /// The source that a join reads, such as `comments as alias`.
    pub(crate) fn source(&self) -> String {
        match &self.alias {
            Some(alias) => format!("{} as {alias}", self.table),
            None => self.table.to_owned(),
        }
    }
}
