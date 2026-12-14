//! The relation itself.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::marker::PhantomData;
use std::sync::Arc;

use laravel::db::{self, Builder, Condition, IntoCondition, Value, col};
use laravel::model::Model;
use laravel::str::Str;

use crate::key::{Key, Kind, RELATED_KEY, key_of, pairs};
use crate::through::Through;

/// The most parent keys that one eager-loading query binds, as laravel-rust's own eager loads.
/// More parents run several queries, so no query passes a database's limit on bound parameters.
const CHUNK: usize = 1000;

/// The alias of the derived table that [`BelongsToThrough::exists`] reads when the parent's table
/// also takes part in the related query, as in a relation of a model to another row of its table.
const DERIVED: &str = "laravel_reserved_0";

/// The column alias of the through key in that derived table, as the PHP package's
/// `BelongsToThrough::THROUGH_KEY`.
pub const THROUGH_KEY: &str = "laravel_through_key";

/// A clause that every query of the relation's related models takes.
type Constraint<N> = Arc<dyn Fn(Builder<N>) -> Builder<N> + Send + Sync>;

/// The intermediate models of a relation, from the one next to the related model to the one next
/// to the parent: one [`Through`], or an array of them.
///
/// An empty array doesn't compile, as the PHP package requires at least one intermediate model.
/// The trait is sealed: only the crate's own implementations exist, so a path is never empty.
pub trait IntoPath: sealed::Sealed {
    /// The intermediate models, in order.
    fn into_path(self) -> Vec<Through>;
}

mod sealed {
    use crate::through::Through;

    pub trait Sealed {}

    impl Sealed for Through {}

    impl<const LENGTH: usize> Sealed for [Through; LENGTH] {}
}

impl IntoPath for Through {
    fn into_path(self) -> Vec<Through> {
        vec![self]
    }
}

impl<const LENGTH: usize> IntoPath for [Through; LENGTH] {
    fn into_path(self) -> Vec<Through> {
        const {
            assert!(
                LENGTH > 0,
                "a belongs-to-through relation needs an intermediate model"
            );
        };
        self.into()
    }
}

/// A relation from a model `P` to the model `N` that it belongs to through one or more
/// intermediate models, the inverse of a has-many-through relation.
///
/// `Comment` → belongs to → `Post` → belongs to → `User` → belongs to → `Country` is
/// `belongs_to_through(Country::query, [through::<User>(), through::<Post>()])`: the
/// intermediate models run from the related model to the parent, as in the PHP package.
///
/// By default, each intermediate model refers to its predecessor through a column named after the
/// predecessor's singular table and `_id`, such as `posts.user_id`, and to the predecessor's key.
/// [`Through::foreign_key`], [`foreign_key_lookup`](Self::foreign_key_lookup),
/// [`local_key_lookup`](Self::local_key_lookup) and [`prefix`](Self::prefix) change the columns.
///
/// The relation reads the related model through joins:
///
/// ```sql
/// select countries.* from countries
/// inner join users on users.country_id = countries.id
/// inner join posts on posts.user_id = users.id
/// where posts.id = ?  -- the comment's post_id
/// ```
#[must_use]
pub struct BelongsToThrough<P: Model, N: Model> {
    related: fn() -> Builder<N>,
    throughs: Vec<Through>,
    prefix: String,
    foreign_keys: HashMap<String, String>,
    local_keys: HashMap<String, String>,
    trashed: Vec<String>,
    constraints: Vec<Constraint<N>>,
    marker: PhantomData<fn(&P) -> N>,
}

/// Returns the relation from `P` to `N` through `path`, as the PHP package's
/// `$this->belongsToThrough(N::class, path)`.
///
/// `related` is the related model's `query` function, such as `Country::query`, which
/// `#[model]` generates. `path` is one [`through`](crate::through) model or an array of them, from
/// the related model to the parent.
pub fn belongs_to_through<P: Model, N: Model>(
    related: fn() -> Builder<N>,
    path: impl IntoPath,
) -> BelongsToThrough<P, N> {
    BelongsToThrough::new(related, path)
}

impl<P: Model, N: Model> BelongsToThrough<P, N> {
    /// Returns the relation from `P` to `N` through `path`, like [`belongs_to_through`].
    pub fn new(related: fn() -> Builder<N>, path: impl IntoPath) -> Self {
        Self {
            related,
            throughs: path.into_path(),
            prefix: String::new(),
            foreign_keys: HashMap::new(),
            local_keys: HashMap::new(),
            trashed: Vec::new(),
            constraints: Vec::new(),
            marker: PhantomData,
        }
    }

    /// Names the column that refers to model `M`'s table, as the PHP package's
    /// `foreignKeyLookup: [M::class => column]`.
    ///
    /// The column lives on the model after `M` in the path: the parent when `M` is the last
    /// intermediate model. As in the PHP package, the lookup goes by table, so it also applies to
    /// an aliased model of the same table, and it wins over a column that [`Through::foreign_key`]
    /// gave.
    pub fn foreign_key_lookup<M: Model>(mut self, column: impl Into<String>) -> Self {
        self.foreign_keys
            .insert(M::META.table.to_owned(), column.into());
        self
    }

    /// Names the column of model `M`'s table that the next model's foreign key refers to, instead
    /// of `M`'s key, as the PHP package's `localKeyLookup: [M::class => column]`.
    pub fn local_key_lookup<M: Model>(mut self, column: impl Into<String>) -> Self {
        self.local_keys
            .insert(M::META.table.to_owned(), column.into());
        self
    }

    /// Prefixes the parent's foreign key, as the PHP package's `$prefix` argument: with
    /// `custom_`, a comment refers to its post through `custom_post_id`.
    pub fn prefix(mut self, prefix: impl Into<String>) -> Self {
        self.prefix = prefix.into();
        self
    }

    /// Includes the rows whose intermediate model is soft-deleted, for each of the qualified
    /// soft-delete `columns`, such as `users.deleted_at`, as the PHP package's
    /// `withTrashed(['users.deleted_at'])`.
    ///
    /// A column names an intermediate model that [`Through::soft_deletes`] marked, qualified with
    /// its alias when it has one ([`Through::qualified_deleted_at_column`]).
    pub fn with_trashed<C: Into<String>>(mut self, columns: impl IntoIterator<Item = C>) -> Self {
        self.trashed.extend(columns.into_iter().map(Into::into));
        self
    }

    /// Adds clauses to every query of the related models: lazy loads, eager loads and existence
    /// conditions, as constraints chained onto the PHP package's relation method.
    ///
    /// The query joins the intermediate tables, so a clause may filter by their columns too, such
    /// as `col("users.active").eq(true)`.
    ///
    /// When the parent's table takes part in the related query, as in a relation of a comment to
    /// its grandparent comment, [`exists`](Self::exists) reads the related query as a derived
    /// table, so a limit, offset or order of a constraint applies to all the related rows there,
    /// not to each parent's.
    pub fn constrain(
        mut self,
        clauses: impl Fn(Builder<N>) -> Builder<N> + Send + Sync + 'static,
    ) -> Self {
        self.constraints.push(Arc::new(clauses));
        self
    }

    /// The intermediate models, from the one next to the related model to the one next to the
    /// parent, as the PHP package's `getThroughParents`.
    #[must_use]
    pub fn through_parents(&self) -> &[Through] {
        &self.throughs
    }

    /// The parent's column that refers to the last intermediate model, with the
    /// [`prefix`](Self::prefix), such as `post_id`, as the PHP package's `getFirstForeignKeyName`.
    #[must_use]
    pub fn first_foreign_key_name(&self) -> String {
        format!(
            "{}{}",
            self.prefix,
            self.foreign_key_name(Node::Through(self.last()))
        )
    }

    /// The last intermediate model's column that the parent's foreign key refers to, qualified,
    /// such as `posts.id`, as the PHP package's `getQualifiedFirstLocalKeyName`.
    #[must_use]
    pub fn qualified_first_local_key_name(&self) -> String {
        let last = self.last();
        last.qualify(&self.local_key_name(Node::Through(last)))
    }

    /// Returns the query of the model that `parent` belongs to, with the intermediate tables
    /// joined, to add clauses to before running it, as calling the PHP package's relation method.
    ///
    /// A parent whose foreign key is NULL gets a query whose local key `is null`, as the PHP
    /// package's `where(local, '=', null)`.
    ///
    /// # Errors
    ///
    /// Returns an error when `P` has no field for the [first foreign
    /// key](Self::first_foreign_key_name), or its type can't be a key.
    pub fn query(&self, parent: &P) -> laravel::Result<Builder<N>> {
        let value = self.parent_value(parent)?;
        let query = self.related_query();
        let local_key = col(self.qualified_first_local_key_name());
        Ok(match key_of(&value, &self.first_foreign_key_name())? {
            Some(_) => query.filter(local_key.eq(value)),
            None => query.filter(local_key.is_null()),
        })
    }

    /// Returns the model that `parent` belongs to, or `None` when there's none, as reading the PHP
    /// package's relation property.
    ///
    /// # Errors
    ///
    /// Returns an error when [`query`](Self::query) does, the query fails, or a row can't be read
    /// into the model.
    pub async fn get(&self, parent: &P) -> laravel::Result<Option<N>> {
        self.query(parent)?.first().await
    }

    /// Returns the model that each of `parents` belongs to, in the order of `parents`, as the PHP
    /// package's eager loading (`with`, `load`).
    ///
    /// A related model that several parents belong to is cloned for each of them. The query binds
    /// at most 1000 parent keys, so more parents run it once per 1000.
    ///
    /// # Errors
    ///
    /// Returns an error when [`query`](Self::query) would, a query fails, or a row can't be read.
    pub async fn eager_load(&self, parents: &[P]) -> laravel::Result<Vec<Option<N>>> {
        self.eager_load_with(parents, |query| query).await
    }

    /// [`eager_load`](Self::eager_load) with `clauses` added to the related query, as the PHP
    /// package's `with(['country' => fn ($query) => ...])`.
    ///
    /// # Errors
    ///
    /// Returns an error when [`query`](Self::query) would, a query fails, or a row can't be read.
    pub async fn eager_load_with(
        &self,
        parents: &[P],
        clauses: impl FnOnce(Builder<N>) -> Builder<N>,
    ) -> laravel::Result<Vec<Option<N>>> {
        if parents.is_empty() {
            return Ok(Vec::new());
        }
        let foreign_key = self.first_foreign_key_name();
        let field = Self::parent_field(&foreign_key)?;
        let mut keys = Vec::with_capacity(parents.len());
        let mut values = Vec::new();
        let mut seen = HashSet::new();
        let mut kind = None;
        for parent in parents {
            let value = (field.value)(parent);
            let key = key_of(&value, &foreign_key)?.map(|(key, key_kind)| {
                kind.get_or_insert(key_kind);
                if seen.insert(key.clone()) {
                    values.push(value);
                }
                key
            });
            keys.push(key);
        }
        let Some(kind) = kind else {
            return Ok(vec![None; parents.len()]);
        };

        let (dictionary, models) = self
            .fetch(clauses(self.related_query()), values, kind)
            .await?;
        Ok(keys
            .into_iter()
            .map(|key| {
                let related = dictionary.get(&key?)?;
                models.get(related).cloned()
            })
            .collect())
    }

    /// Runs the eager-loading queries for the distinct foreign key `values`: the related model's
    /// key for each through key, and the related models by their keys.
    async fn fetch(
        &self,
        query: Builder<N>,
        values: Vec<Value<'_>>,
        kind: Kind,
    ) -> laravel::Result<(HashMap<Key, N::Key>, HashMap<N::Key, N>)> {
        let local_key = self.qualified_first_local_key_name();
        let mut dictionary = HashMap::new();
        let mut models = HashMap::new();
        for chunk in values.chunks(CHUNK) {
            let query = query.clone().filter(col(&local_key).is_in(chunk.iter()));
            let related_key = col(format!("{}.{}", N::META.table, N::META.key.name()));
            let keys =
                Self::keyed(query.clone(), &local_key).add_select([related_key.alias(RELATED_KEY)]);
            for (through, related) in pairs::<N>(keys, kind).await? {
                if let Some(through) = through {
                    // The last row wins, as in the PHP package's dictionary.
                    dictionary.insert(through, related);
                }
            }
            let fetched = query.get().await?;
            models.extend(
                fetched
                    .into_iter()
                    .map(|model| (N::META.key.get(&model).clone(), model)),
            );
        }
        Ok((dictionary, models))
    }

    /// Returns the condition that a parent belongs to a related model, as a correlated `exists`
    /// subquery, as the PHP package's `has('country')`.
    ///
    /// Negate it with `!` for `doesntHave`. When the parent's table takes part in the related
    /// query too, as in a relation of a comment to its grandparent comment, the related query
    /// runs as a derived table, so its own table doesn't hide the parent's. A limit or offset in
    /// the [constraints](Self::constrain) then applies to the whole derived table, not to each
    /// parent: laravel-rust can't alias the model query's own table, which a correlated subquery
    /// would need.
    ///
    /// # Errors
    ///
    /// Returns an error when `P` has no field for the [first foreign
    /// key](Self::first_foreign_key_name).
    pub fn exists(&self) -> laravel::Result<Condition> {
        self.existence(self.related_query())
    }

    /// Returns the condition that a parent belongs to a related model that meets `condition`, as
    /// the PHP package's `whereHas('country', fn ($query) => ...)`.
    ///
    /// # Errors
    ///
    /// Returns an error when [`exists`](Self::exists) does.
    pub fn exists_where(&self, condition: impl IntoCondition) -> laravel::Result<Condition> {
        self.existence(self.related_query().filter(condition))
    }

    fn existence(&self, query: Builder<N>) -> laravel::Result<Condition> {
        let foreign_key = self.first_foreign_key_name();
        Self::parent_field(&foreign_key)?;
        let parent_column = col(format!("{}.{foreign_key}", P::META.table));
        let local_key = col(self.qualified_first_local_key_name());

        let parent_table_joined = N::META.table == P::META.table
            || self
                .throughs
                .iter()
                .any(|through| through.qualifier() == P::META.table);
        if !parent_table_joined {
            return Ok(db::exists(query.filter(local_key.eq(parent_column))));
        }

        let keys = Self::keyed(query, &self.qualified_first_local_key_name());
        let derived = db::table(db::sub(keys, DERIVED))
            .filter(col(format!("{DERIVED}.{THROUGH_KEY}")).eq(parent_column));
        Ok(db::exists(derived))
    }

    /// `query` selecting the related model's columns and `local_key` as [`THROUGH_KEY`], as the
    /// PHP package's `select(related.*, local as laravel_through_key)`. It keeps the related
    /// columns, so a `distinct` or an order of the query still finds its columns in the select.
    fn keyed(query: Builder<N>, local_key: &str) -> Builder {
        query
            .select_column(col(format!("{}.*", N::META.table)))
            .add_select([col(local_key).alias(THROUGH_KEY)])
    }

    /// The related model's query with the intermediate tables joined, the soft-deleted
    /// intermediate rows left out and the [constraints](Self::constrain) added, as the PHP
    /// package's `performJoins`.
    fn related_query(&self) -> Builder<N> {
        let mut query = (self.related)();
        let mut predecessor = Node::Related;
        for through in &self.throughs {
            let foreign_key = through.qualify(&self.foreign_key_name(predecessor));
            let local_key = predecessor.qualify::<N>(&self.local_key_name(predecessor));
            query = query.join(through.source(), col(foreign_key).eq(col(local_key)));
            if let Some(deleted_at) = through.qualified_deleted_at_column()
                && !self.trashed.contains(&deleted_at)
            {
                query = query.filter(col(deleted_at).is_null());
            }
            predecessor = Node::Through(through);
        }
        self.constraints
            .iter()
            .fold(query, |query, clauses| clauses(query))
    }

    /// The column that refers to `node`, on the model after it, as the PHP package's
    /// `getForeignKeyName`.
    ///
    /// A [`foreign_key_lookup`](Self::foreign_key_lookup) of the node's table wins, then the
    /// node's own [`Through::foreign_key`], then the default.
    fn foreign_key_name(&self, node: Node<'_>) -> String {
        let table = node.table::<N>();
        if let Some(column) = self.foreign_keys.get(table) {
            return column.clone();
        }
        match node {
            Node::Through(Through {
                foreign_key: Some(column),
                ..
            }) => column.clone(),
            _ => format!("{}_id", table.singular()),
        }
    }

    /// The column of `node` that the next model refers to, as the PHP package's
    /// `getLocalKeyName`.
    fn local_key_name(&self, node: Node<'_>) -> String {
        match self.local_keys.get(node.table::<N>()) {
            Some(column) => column.clone(),
            None => node.key::<N>().to_owned(),
        }
    }

    fn last(&self) -> &Through {
        let Some(last) = self.throughs.last() else {
            unreachable!("`IntoPath` gives at least one intermediate model");
        };
        last
    }

    /// The parent's field for `column`.
    fn parent_field(column: &str) -> laravel::Result<&'static laravel::model::Field<P>> {
        P::META.columns.iter().find(|field| field.name == column).ok_or_else(|| {
            laravel::Error::msg(format!(
                "`{}` has no column `{column}`, which its belongs-to-through relation to `{}` reads",
                P::META.name,
                N::META.name,
            ))
        })
    }

    /// The value of the parent's [first foreign key](Self::first_foreign_key_name).
    fn parent_value<'p>(&self, parent: &'p P) -> laravel::Result<Value<'p>> {
        let field = Self::parent_field(&self.first_foreign_key_name())?;
        Ok((field.value)(parent))
    }
}

/// A model of the relation's path: the related model or an intermediate one.
#[derive(Clone, Copy)]
enum Node<'a> {
    Related,
    Through(&'a Through),
}

impl Node<'_> {
    fn table<N: Model>(self) -> &'static str {
        match self {
            Self::Related => N::META.table,
            Self::Through(through) => through.table,
        }
    }

    fn key<N: Model>(self) -> &'static str {
        match self {
            Self::Related => N::META.key.name(),
            Self::Through(through) => through.key,
        }
    }

    fn qualify<N: Model>(self, column: &str) -> String {
        match self {
            Self::Related => format!("{}.{column}", N::META.table),
            Self::Through(through) => through.qualify(column),
        }
    }
}

impl<P: Model, N: Model> Clone for BelongsToThrough<P, N> {
    fn clone(&self) -> Self {
        Self {
            related: self.related,
            throughs: self.throughs.clone(),
            prefix: self.prefix.clone(),
            foreign_keys: self.foreign_keys.clone(),
            local_keys: self.local_keys.clone(),
            trashed: self.trashed.clone(),
            constraints: self.constraints.clone(),
            marker: PhantomData,
        }
    }
}

impl<P: Model, N: Model> fmt::Debug for BelongsToThrough<P, N> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("BelongsToThrough")
            .field("parent", &P::META.name)
            .field("related", &N::META.name)
            .field("throughs", &self.throughs)
            .field("prefix", &self.prefix)
            .field("foreign_keys", &self.foreign_keys)
            .field("local_keys", &self.local_keys)
            .field("trashed", &self.trashed)
            .field("constraints", &self.constraints.len())
            .finish()
    }
}
