//! Every scenario on in-memory SQLite, and the relation's definition.

#![allow(missing_docs)]

mod common;

use common::*;
use laravel_belongs_to_through::{BelongsToThrough, THROUGH_KEY, belongs_to_through, through};

scenario_tests!(app = sqlite);

/// `testGetThroughParents`.
#[test]
fn through_parents() {
    let relation = Comment::country();
    let parents = relation.through_parents();
    assert_eq!(parents.len(), 2);
    assert_eq!(parents[0].model(), "User");
    assert_eq!(parents[1].model(), "Post");
    assert_eq!(parents[0].table(), "users");
    assert_eq!(parents[0].table_alias(), None);
    assert_eq!(
        parents[0].qualified_deleted_at_column().as_deref(),
        Some("users.deleted_at")
    );
    assert_eq!(parents[1].qualified_deleted_at_column(), None);
}

#[test]
fn key_names() {
    assert_eq!(Comment::country().first_foreign_key_name(), "post_id");
    assert_eq!(
        Comment::country().qualified_first_local_key_name(),
        "posts.id"
    );
    assert_eq!(
        Comment::country_with_prefix().first_foreign_key_name(),
        "custom_post_id"
    );
    assert_eq!(
        Comment::country_with_custom_foreign_keys().first_foreign_key_name(),
        "custom_post_id"
    );
    let grandparent = Comment::grandparent();
    assert_eq!(grandparent.first_foreign_key_name(), "parent_id");
    assert_eq!(grandparent.qualified_first_local_key_name(), "alias.id");
    assert_eq!(grandparent.through_parents()[0].qualifier(), "alias");
    let customer = CustomerAddress::vendor_customer();
    assert_eq!(customer.first_foreign_key_name(), "id");
    assert_eq!(
        customer.qualified_first_local_key_name(),
        "vendor_customer_addresses.customer_address_id"
    );
    // The default foreign key is the singular table, as `Str::singular` in the PHP package.
    let addresses: BelongsToThrough<VendorCustomerAddress, CustomerAddress> =
        belongs_to_through(CustomerAddress::query, through::<VendorCustomerAddress>());
    assert_eq!(
        addresses.first_foreign_key_name(),
        "vendor_customer_address_id"
    );
    assert_eq!(THROUGH_KEY, "laravel_through_key");
}

#[test]
fn debug_names_the_models() {
    let debug = format!("{:?}", Comment::country_with_trashed_user());
    assert!(debug.contains("\"Comment\""), "{debug}");
    assert!(debug.contains("\"Country\""), "{debug}");
    assert!(debug.contains("users.deleted_at"), "{debug}");
}

#[laravel::test(app = sqlite)]
async fn joins_from_the_related_model_to_the_parent() -> laravel::Result<()> {
    let sql = Comment::country().query(&comment(31).await?)?.to_sql()?;
    let sql = sql.text();
    let users = sql.find("join `users` on `users`.`country_id` = `countries`.`id`");
    let posts = sql.find("join `posts` on `posts`.`user_id` = `users`.`id`");
    assert!(users.is_some() && posts.is_some() && users < posts, "{sql}");
    assert!(sql.contains("`users`.`deleted_at` is null"), "{sql}");
    assert!(sql.contains("`posts`.`id` = ?"), "{sql}");
    // `to_sql` shows the query as built; running it selects the country's own columns, as
    // `statements_across_intermediate_tables` shows.

    let sql = Comment::grandparent()
        .query(&comment(35).await?)?
        .to_sql()?
        .text()
        .to_owned();
    assert!(
        sql.contains("join `comments` as `alias` on `alias`.`parent_id` = `comments`.`id`"),
        "{sql}"
    );

    // An inline foreign key names the column that refers to its own model only, also when it is
    // aliased: here the parent's column, while the related comments keep the default.
    let inline: BelongsToThrough<Comment, Comment> = belongs_to_through(
        Comment::query,
        through::<Comment>().alias("alias").foreign_key("parent_id"),
    );
    assert_eq!(inline.first_foreign_key_name(), "parent_id");
    let sql = inline
        .query(&comment(35).await?)?
        .to_sql()?
        .text()
        .to_owned();
    assert!(
        sql.contains("join `comments` as `alias` on `alias`.`comment_id` = `comments`.`id`"),
        "{sql}"
    );
    Ok(())
}

#[laravel::test(app = sqlite)]
async fn a_missing_foreign_key_field_is_an_error() -> laravel::Result<()> {
    let relation = Comment::country().prefix("missing_");
    let error = relation.get(&comment(31).await?).await.unwrap_err();
    assert!(
        error
            .to_string()
            .contains("`Comment` has no column `missing_post_id`"),
        "{error}"
    );
    assert!(relation.exists().is_err());
    assert!(relation.eager_load(&comments().await?).await.is_err());
    Ok(())
}

/// The statements that cross the intermediate tables, whole, so a laravel-rust release that builds
/// them differently shows here.
#[laravel::test(app = sqlite)]
async fn statements_across_intermediate_tables() -> laravel::Result<()> {
    let comments = comments().await?;
    let queries = record_queries();
    let joined = "inner join `users` on `users`.`country_id` = `countries`.`id` \
        inner join `posts` on `posts`.`user_id` = `users`.`id` \
        where `users`.`deleted_at` is null and `posts`.`id`";

    Comment::country().get(&comments[0]).await?;
    assert_eq!(
        take(&queries),
        [format!(
            "select `countries`.`id` from `countries` {joined} = ? limit 1"
        )]
    );

    Comment::country().eager_load(&comments).await?;
    assert_eq!(
        take(&queries),
        [
            format!(
                "select `countries`.*, `posts`.`id` as `laravel_through_key`, \
                 `countries`.`id` as `laravel_related_key` from `countries` {joined} in (?, ?, ?)"
            ),
            format!("select `countries`.`id` from `countries` {joined} in (?, ?, ?)"),
        ]
    );

    let ids = Comment::query().filter(Comment::country().exists()?);
    ids.pluck(Comment::id).await?;
    let ids = Comment::query().filter(Comment::grandparent().exists()?);
    ids.pluck(Comment::id).await?;
    let exists: Vec<String> = take(&queries)
        .iter()
        .map(|sql| sql[sql.find("exists (").unwrap()..].to_owned())
        .collect();
    assert_eq!(
        exists,
        [
            format!("exists (select * from `countries` {joined} = `comments`.`post_id`)"),
            "exists (select * from (select `comments`.*, `alias`.`id` as `laravel_through_key` \
             from `comments` inner join `comments` as `alias` \
             on `alias`.`parent_id` = `comments`.`id`) as `laravel_reserved_0` \
             where `laravel_reserved_0`.`laravel_through_key` = `comments`.`parent_id`)"
                .to_owned(),
        ]
    );
    Ok(())
}
