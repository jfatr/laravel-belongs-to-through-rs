use laravel::db::AnyTransaction;

/// The PHP package's test schema (`tests/TestCase.php`).
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("countries", |table| {
            table.id();
        })
        .await?;
    tx.schema()
        .create("users", |table| {
            table.id();
            table.big_integer("country_id");
            table.soft_deletes();
            // Not in the PHP fixture: a soft-delete column under another name.
            table.timestamp("removed_at").nullable();
        })
        .await?;
    tx.schema()
        .create("posts", |table| {
            table.id();
            table.big_integer("user_id").nullable();
            table.big_integer("custom_user_id").nullable();
        })
        .await?;
    tx.schema()
        .create("comments", |table| {
            table.id();
            table.big_integer("post_id").nullable();
            table.big_integer("custom_post_id").nullable();
            table.big_integer("parent_id").nullable();
            // Not in the PHP fixture: the default column that refers to another comment.
            table.big_integer("comment_id").nullable();
        })
        .await?;
    tx.schema()
        .create("vendor_customers", |table| {
            table.id();
        })
        .await?;
    tx.schema()
        .create("customer_addresses", |table| {
            table.id();
        })
        .await?;
    tx.schema()
        .create("vendor_customer_addresses", |table| {
            table.id();
            table.big_integer("vendor_customer_id");
            table.big_integer("customer_address_id");
        })
        .await
}
