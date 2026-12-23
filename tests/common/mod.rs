//! The PHP package's test fixture (`tests/TestCase.php`, `tests/Models`) and the scenarios of its
//! `BelongsToThroughTest`, shared by the SQLite, PostgreSQL and MySQL tests.

#![allow(dead_code, missing_docs)]

use std::sync::{Arc, Mutex};

use laravel::Application;
use laravel::db::{self, Values};
use laravel::model::model;
use laravel::str::{Ulid, Uuid};
use laravel::time::Timestamp;
use laravel_belongs_to_through::{BelongsToThrough, Through, belongs_to_through, through};

#[model]
pub struct Country {
    pub id: i64,
}

/// Soft-deleting in the PHP fixture. laravel-rust models have no `SoftDeletes`, so the relations
/// mark the intermediate model with `Through::soft_deletes` instead.
#[model]
pub struct User {
    pub id: i64,
    pub country_id: i64,
}

#[model]
pub struct Post {
    pub id: i64,
    pub user_id: Option<i64>,
    pub custom_user_id: Option<i64>,
}

#[model]
pub struct Comment {
    pub id: i64,
    pub post_id: Option<i64>,
    pub custom_post_id: Option<i64>,
    pub parent_id: Option<i64>,
}

#[model]
pub struct VendorCustomer {
    pub id: i64,
}

#[model]
pub struct CustomerAddress {
    pub id: i64,
}

#[model]
pub struct VendorCustomerAddress {
    pub id: i64,
    pub vendor_customer_id: i64,
    pub customer_address_id: i64,
}

/// Not in the PHP fixture: a team keyed by a UUID.
#[model]
pub struct Team {
    pub id: Uuid,
}

/// Not in the PHP fixture: a member keyed by a ULID.
#[model]
pub struct Member {
    pub id: Ulid,
    pub team_id: Uuid,
}

/// Not in the PHP fixture: a task that refers to its member by a ULID.
#[model]
pub struct Task {
    pub id: i64,
    pub member_id: Option<Ulid>,
}

/// The team of the seeded members.
pub fn team_id() -> Uuid {
    "6ba7b810-9dad-11d1-80b4-00c04fd430c8".parse().unwrap()
}

/// The seeded members, the second one in a team that doesn't exist. Parsed from uppercase, which
/// laravel-rust stores in lowercase.
pub fn member_ids() -> [Ulid; 2] {
    [
        "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap(),
        "01BX5ZZKBKACTAV9WEVGEMMVRZ".parse().unwrap(),
    ]
}

/// The `users` intermediate model, which soft-deletes.
pub fn users() -> Through {
    through::<User>().soft_deletes()
}

impl Comment {
    pub fn country() -> BelongsToThrough<Comment, Country> {
        belongs_to_through(Country::query, [users(), through::<Post>()])
    }

    pub fn country_with_custom_foreign_keys() -> BelongsToThrough<Comment, Country> {
        belongs_to_through(
            Country::query,
            [users().foreign_key("custom_user_id"), through::<Post>()],
        )
        .foreign_key_lookup::<Post>("custom_post_id")
    }

    pub fn country_with_trashed_user() -> BelongsToThrough<Comment, Country> {
        Self::country().with_trashed(["users.deleted_at"])
    }

    pub fn country_with_prefix() -> BelongsToThrough<Comment, Country> {
        belongs_to_through(Country::query, [users(), through::<Post>()]).prefix("custom_")
    }

    pub fn grandparent() -> BelongsToThrough<Comment, Comment> {
        belongs_to_through(Comment::query, through::<Comment>().alias("alias"))
            .foreign_key_lookup::<Comment>("parent_id")
    }

    pub fn user() -> BelongsToThrough<Comment, User> {
        belongs_to_through(User::query, through::<Post>())
    }
}

impl Task {
    pub fn team() -> BelongsToThrough<Task, Team> {
        belongs_to_through(Team::query, through::<Member>())
    }
}

impl CustomerAddress {
    pub fn vendor_customer() -> BelongsToThrough<CustomerAddress, VendorCustomer> {
        belongs_to_through(VendorCustomer::query, through::<VendorCustomerAddress>())
            .foreign_key_lookup::<VendorCustomerAddress>("id")
            .local_key_lookup::<VendorCustomerAddress>("customer_address_id")
    }
}

db::migrations!(pub fn migrations = "tests/migrations");

/// An application on an in-memory SQLite database with the PHP package's rows.
pub fn sqlite() -> Application {
    app("sqlite", "sqlite::memory:")
}

/// An application on the database at `url`, wiped and seeded with the PHP package's rows.
pub fn app(connection: &str, url: &str) -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DB_CONNECTION", connection)
        .with_env("DATABASE_URL", url)
        .with_migrations(migrations())
        .refresh_database()
        .seed(seed)
        .create()
}

async fn insert(table: &str, rows: Vec<Values>) -> laravel::Result<()> {
    db::table(table).insert(rows).await?;
    Ok(())
}

fn ids(ids: &[i64]) -> Vec<Values> {
    ids.iter().map(|id| Values::new().set("id", *id)).collect()
}

/// The rows of the PHP package's `TestCase::seed`.
pub async fn seed() -> laravel::Result<()> {
    insert("countries", ids(&[1, 2, 3])).await?;

    let user = |id: i64, country: i64, deleted_at: Option<Timestamp>, removed_at| {
        Values::new()
            .set("id", id)
            .set("country_id", country)
            .set("deleted_at", deleted_at)
            .set("removed_at", removed_at)
    };
    insert(
        "users",
        vec![
            user(11, 1, None, None),
            user(12, 2, None, Some(Timestamp::now())),
            user(13, 3, Some(Timestamp::now()), None),
        ],
    )
    .await?;

    let post = |id: i64, user: Option<i64>, custom: Option<i64>| {
        Values::new()
            .set("id", id)
            .set("user_id", user)
            .set("custom_user_id", custom)
    };
    insert(
        "posts",
        vec![
            post(21, Some(11), None),
            post(22, Some(12), None),
            post(23, Some(13), None),
            post(24, None, Some(11)),
        ],
    )
    .await?;

    let comment = |id: i64, post: Option<i64>, custom: Option<i64>, parent: Option<i64>| {
        Values::new()
            .set("id", id)
            .set("post_id", post)
            .set("custom_post_id", custom)
            .set("parent_id", parent)
            .set("comment_id", (id == 33).then_some(31_i64))
    };
    insert(
        "comments",
        vec![
            comment(31, Some(21), None, None),
            comment(32, Some(22), None, None),
            comment(33, Some(23), None, None),
            comment(34, None, Some(21), Some(33)),
            comment(35, None, Some(24), Some(34)),
        ],
    )
    .await?;

    insert("vendor_customers", ids(&[41, 42, 43])).await?;
    insert("customer_addresses", ids(&[51, 52, 53])).await?;
    let link = |id: i64, vendor: i64, address: i64| {
        Values::new()
            .set("id", id)
            .set("vendor_customer_id", vendor)
            .set("customer_address_id", address)
    };
    insert(
        "vendor_customer_addresses",
        vec![link(61, 41, 51), link(62, 42, 52)],
    )
    .await?;

    insert("teams", vec![Values::new().set("id", team_id())]).await?;
    let [first, second] = member_ids();
    insert(
        "members",
        vec![
            Values::new().set("id", first).set("team_id", team_id()),
            Values::new()
                .set("id", second)
                .set("team_id", laravel::str::uuid()),
        ],
    )
    .await?;
    let task = |id: i64, member: Option<Ulid>| Values::new().set("id", id).set("member_id", member);
    insert(
        "tasks",
        vec![
            task(71, Some(first)),
            task(72, None),
            task(73, Some(second)),
            task(74, Some(first)),
        ],
    )
    .await
}

/// Record the SQL of every query from now on.
pub fn record_queries() -> Arc<Mutex<Vec<String>>> {
    let queries = Arc::new(Mutex::new(Vec::new()));
    let recorded = Arc::clone(&queries);
    db::listen(move |query| recorded.lock().unwrap().push(query.sql.clone()));
    queries
}

/// The SQL recorded since the last call, emptying the record.
pub fn take(queries: &Arc<Mutex<Vec<String>>>) -> Vec<String> {
    std::mem::take(&mut *queries.lock().unwrap())
}

pub async fn comment(id: i64) -> laravel::Result<Comment> {
    Comment::query().find_or_fail(id).await
}

pub async fn comments() -> laravel::Result<Vec<Comment>> {
    Comment::query().order_by(Comment::id).get().await
}

pub fn id_of<M>(models: &[Option<M>], id: impl Fn(&M) -> i64) -> Vec<Option<i64>> {
    models.iter().map(|model| model.as_ref().map(&id)).collect()
}

pub fn comment_ids(comments: &[Comment]) -> Vec<i64> {
    comments.iter().map(|comment| comment.id).collect()
}

pub mod lost_connection;
pub mod scenarios;

/// One test per scenario of [`scenarios`], on the application that `app` returns.
#[macro_export]
macro_rules! scenario_tests {
    ($(#[$attribute:meta])* app = $app:path) => {
        $crate::scenario_tests!(
            [$(#[$attribute])*] app = $app;
            lazy_loading,
            lazy_loading_with_single_through_model,
            lazy_loading_with_prefix,
            lazy_loading_with_custom_foreign_keys,
            lazy_loading_with_soft_deletes,
            lazy_loading_with_alias,
            lazy_loading_with_null_foreign_key,
            nullable_local_key,
            inline_foreign_key_on_alias,
            distinct_ordered_queries,
            eager_loading,
            eager_loading_with_prefix,
            eager_loading_with_alias,
            eager_loading_shared_models,
            eager_loading_with_constraints,
            lazy_query_takes_clauses,
            eager_loading_in_chunks,
            existence_query,
            existence_query_with_prefix,
            existence_query_with_alias,
            related_model_is_never_trashed,
            with_trashed_intermediate,
            with_trashed_intermediate_and_where_has,
            soft_deletes_column_and_alias,
            custom_local_keys,
            uuid_and_ulid_keys,
            relations_only_read,
            searches_by_text,
        );
    };
    ($attributes:tt app = $app:path; $($name:ident),+ $(,)?) => {
        $($crate::scenario_tests!(@one $attributes $app, $name);)+
    };
    (@one [$($attribute:tt)*] $app:path, $name:ident) => {
        #[laravel::test(app = $app)]
        $($attribute)*
        async fn $name() -> laravel::Result<()> {
            common::scenarios::$name().await
        }
    };
}
