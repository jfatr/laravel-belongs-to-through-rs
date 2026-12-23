//! One function per behaviour, run on every database. The first ones follow the PHP package's
//! `tests/BelongsToThroughTest.php`, test by test.

use laravel::ai;
use laravel::db::{self, Values, Vector, col, values};
use laravel_belongs_to_through::{BelongsToThrough, belongs_to_through, through};

use super::*;

/// `testLazyLoading`.
pub async fn lazy_loading() -> laravel::Result<()> {
    let comment = Comment::query()
        .order_by(Comment::id)
        .first_or_fail()
        .await?;
    let country = Comment::country().get(&comment).await?;
    assert_eq!(country.map(|country| country.id), Some(1));
    Ok(())
}

/// `testLazyLoadingWithSingleThroughModel`.
pub async fn lazy_loading_with_single_through_model() -> laravel::Result<()> {
    let comment = Comment::query()
        .order_by(Comment::id)
        .first_or_fail()
        .await?;
    let user = Comment::user().get(&comment).await?;
    assert_eq!(user.map(|user| user.id), Some(11));
    Ok(())
}

/// `testLazyLoadingWithPrefix`.
pub async fn lazy_loading_with_prefix() -> laravel::Result<()> {
    let country = Comment::country_with_prefix()
        .get(&comment(34).await?)
        .await?;
    assert_eq!(country.map(|country| country.id), Some(1));
    Ok(())
}

/// `testLazyLoadingWithCustomForeignKeys`.
pub async fn lazy_loading_with_custom_foreign_keys() -> laravel::Result<()> {
    let country = Comment::country_with_custom_foreign_keys()
        .get(&comment(35).await?)
        .await?;
    assert_eq!(country.map(|country| country.id), Some(1));
    Ok(())
}

/// `testLazyLoadingWithSoftDeletes` and `testLazyLoadingWithDefault`: comment 33's user is
/// soft-deleted, so it has no country (`None` stands in for the PHP package's `withDefault`).
pub async fn lazy_loading_with_soft_deletes() -> laravel::Result<()> {
    let country = Comment::country().get(&comment(33).await?).await?;
    assert!(country.is_none());
    Ok(())
}

/// `testLazyLoadingWithAlias`.
pub async fn lazy_loading_with_alias() -> laravel::Result<()> {
    let grandparent = Comment::grandparent().get(&comment(35).await?).await?;
    assert_eq!(grandparent.map(|comment| comment.id), Some(33));
    Ok(())
}

/// A NULL foreign key reads the rows whose local key is NULL, as the PHP package's
/// `where(local, '=', null)`: none for a primary key.
pub async fn lazy_loading_with_null_foreign_key() -> laravel::Result<()> {
    let comment = comment(34).await?;
    let queries = record_queries();
    assert!(Comment::country().get(&comment).await?.is_none());
    assert_eq!(take(&queries).len(), 1);
    let query = Comment::country().query(&comment)?;
    assert!(query.first().await?.is_none());
    Ok(())
}

/// A NULL foreign key on a nullable custom local key finds the rows whose local key is NULL too.
pub async fn nullable_local_key() -> laravel::Result<()> {
    let relation = belongs_to_through::<Comment, User>(User::query, through::<Post>())
        .local_key_lookup::<Post>("custom_user_id");
    let comment = comment(34).await?;
    assert_eq!(relation.query(&comment)?.count().await?, 3);
    assert!(relation.get(&comment).await?.is_some());
    Ok(())
}

/// A `distinct` query ordered by a related column that isn't the key, in eager loading and in a
/// self-relation existence check.
pub async fn distinct_ordered_queries() -> laravel::Result<()> {
    let comments = comments().await?;
    let users = Comment::user()
        .eager_load_with(&comments, |query| {
            query.distinct().order_by(User::country_id)
        })
        .await?;
    assert_eq!(
        id_of(&users, |user| user.id),
        [Some(11), Some(12), Some(13), None, None]
    );

    let relation =
        Comment::grandparent().constrain(|query| query.distinct().order_by(Comment::post_id));
    let has = Comment::query().filter(relation.exists()?).get().await?;
    assert_eq!(comment_ids(&has), [35]);
    Ok(())
}

/// `testEagerLoading` and `testLazyEagerLoading`.
pub async fn eager_loading() -> laravel::Result<()> {
    let comments = comments().await?;
    let countries = Comment::country().eager_load(&comments).await?;
    assert_eq!(
        id_of(&countries, |country| country.id),
        [Some(1), Some(2), None, None, None]
    );
    Ok(())
}

/// `testEagerLoadingWithPrefix`.
pub async fn eager_loading_with_prefix() -> laravel::Result<()> {
    let comments = comments().await?;
    let countries = Comment::country_with_prefix().eager_load(&comments).await?;
    assert_eq!(
        id_of(&countries, |country| country.id),
        [None, None, None, Some(1), None]
    );
    Ok(())
}

/// Eager loading with an alias, and with no parents.
pub async fn eager_loading_with_alias() -> laravel::Result<()> {
    let comments = comments().await?;
    let grandparents = Comment::grandparent().eager_load(&comments).await?;
    assert_eq!(
        id_of(&grandparents, |comment| comment.id),
        [None, None, None, None, Some(33)]
    );
    assert!(Comment::grandparent().eager_load(&[]).await?.is_empty());
    Ok(())
}

/// Parents that share a related model each get a copy of it, and parents that share a foreign key
/// bind it once.
pub async fn eager_loading_shared_models() -> laravel::Result<()> {
    let mut comments = comments().await?;
    comments.extend(comments.clone());
    let queries = record_queries();
    let users = Comment::user().eager_load(&comments).await?;
    let recorded = take(&queries);
    assert_eq!(
        id_of(&users, |user| user.id),
        [
            Some(11),
            Some(12),
            Some(13),
            None,
            None,
            Some(11),
            Some(12),
            Some(13),
            None,
            None
        ]
    );
    assert_eq!(recorded.len(), 2, "{recorded:#?}");
    assert!(
        recorded
            .iter()
            .all(|sql| sql.matches('?').count() + sql.matches('$').count() == 3)
    );
    Ok(())
}

/// `with(['country' => fn ($query) => ...])` and constraints on the relation itself.
pub async fn eager_loading_with_constraints() -> laravel::Result<()> {
    let comments = comments().await?;
    let countries = Comment::country()
        .eager_load_with(&comments, |query| query.filter(Country::id.ne(1)))
        .await?;
    assert_eq!(
        id_of(&countries, |country| country.id),
        [None, Some(2), None, None, None]
    );

    let constrained = Comment::country().constrain(|query| query.filter(col("users.id").ne(12)));
    let countries = constrained.eager_load(&comments).await?;
    assert_eq!(
        id_of(&countries, |country| country.id),
        [Some(1), None, None, None, None]
    );
    assert!(constrained.get(&comment(32).await?).await?.is_none());
    Ok(())
}

/// Constraints chained onto the lazy query, as onto the PHP package's relation method.
pub async fn lazy_query_takes_clauses() -> laravel::Result<()> {
    let comment = comment(31).await?;
    let found = Comment::country()
        .query(&comment)?
        .filter(Country::id.eq(1));
    assert_eq!(found.count().await?, 1);
    let missing = Comment::country()
        .query(&comment)?
        .filter(Country::id.eq(2));
    assert_eq!(missing.first().await?.map(|country| country.id), None);
    Ok(())
}

/// More parents than one query binds run one query pair per 1000 keys.
pub async fn eager_loading_in_chunks() -> laravel::Result<()> {
    let posts = (1000..2500_i64)
        .map(|id| Values::new().set("id", id).set("user_id", 11 + id % 2))
        .collect::<Vec<_>>();
    for chunk in posts.chunks(500) {
        db::table("posts").insert(chunk.to_vec()).await?;
    }
    let comments = (1000..2500_i64)
        .map(|id| Values::new().set("id", id + 10_000).set("post_id", id))
        .collect::<Vec<_>>();
    for chunk in comments.chunks(500) {
        db::table("comments").insert(chunk.to_vec()).await?;
    }
    let comments = Comment::query()
        .filter(Comment::id.ge(10_000))
        .order_by(Comment::id)
        .get()
        .await?;

    let queries = record_queries();
    let countries = Comment::country().eager_load(&comments).await?;
    assert_eq!(take(&queries).len(), 4);
    assert_eq!(countries.len(), 1500);
    for (comment, country) in comments.iter().zip(&countries) {
        let expected = if comment.post_id.unwrap() % 2 == 0 {
            1
        } else {
            2
        };
        assert_eq!(country.as_ref().map(|country| country.id), Some(expected));
    }
    Ok(())
}

/// `testExistenceQuery`, with `doesntHave` and `whereHas`.
pub async fn existence_query() -> laravel::Result<()> {
    let has = Comment::query()
        .filter(Comment::country().exists()?)
        .order_by(Comment::id)
        .get()
        .await?;
    assert_eq!(comment_ids(&has), [31, 32]);

    let missing = Comment::query()
        .filter(!Comment::country().exists()?)
        .order_by(Comment::id)
        .get()
        .await?;
    assert_eq!(comment_ids(&missing), [33, 34, 35]);

    let second = Comment::query()
        .filter(Comment::country().exists_where(Country::id.eq(2))?)
        .get()
        .await?;
    assert_eq!(comment_ids(&second), [32]);
    Ok(())
}

/// `testExistenceQueryWithPrefix`.
pub async fn existence_query_with_prefix() -> laravel::Result<()> {
    let has = Comment::query()
        .filter(Comment::country_with_prefix().exists()?)
        .get()
        .await?;
    assert_eq!(comment_ids(&has), [34]);
    Ok(())
}

/// An existence query of a relation to another row of the parent's table. The PHP package
/// compares the inner table with itself here; the port reads the related rows as a derived table.
pub async fn existence_query_with_alias() -> laravel::Result<()> {
    let has = Comment::query()
        .filter(Comment::grandparent().exists()?)
        .get()
        .await?;
    assert_eq!(comment_ids(&has), [35]);

    let none = Comment::query()
        .filter(Comment::grandparent().exists_where(Comment::id.ne(33))?)
        .get()
        .await?;
    assert!(none.is_empty());
    Ok(())
}

/// `testWithTrashed`: the related model itself isn't soft-deleting in laravel-rust, so comment
/// 33's user is found without `withTrashed()`.
pub async fn related_model_is_never_trashed() -> laravel::Result<()> {
    let user = Comment::user().get(&comment(33).await?).await?;
    assert_eq!(user.map(|user| user.id), Some(13));
    Ok(())
}

/// `testWithTrashedIntermediate`.
pub async fn with_trashed_intermediate() -> laravel::Result<()> {
    let country = Comment::country()
        .with_trashed(["users.deleted_at"])
        .get(&comment(33).await?)
        .await?;
    assert_eq!(country.map(|country| country.id), Some(3));

    let comments = comments().await?;
    let countries = Comment::country_with_trashed_user()
        .eager_load(&comments)
        .await?;
    assert_eq!(
        id_of(&countries, |country| country.id),
        [Some(1), Some(2), Some(3), None, None]
    );
    Ok(())
}

/// `testWithTrashedIntermediateAndWhereHas`.
pub async fn with_trashed_intermediate_and_where_has() -> laravel::Result<()> {
    let has = Comment::query()
        .filter(Comment::country_with_trashed_user().exists()?)
        .order_by(Comment::id)
        .get()
        .await?;
    assert_eq!(comment_ids(&has), [31, 32, 33]);
    Ok(())
}

/// A soft-delete column under another name, on an aliased model: user 12 is removed, user 13's
/// `deleted_at` isn't the marked column.
pub async fn soft_deletes_column_and_alias() -> laravel::Result<()> {
    let relation = belongs_to_through::<Comment, Country>(
        Country::query,
        [
            through::<User>()
                .alias("authors")
                .soft_deletes_column("removed_at"),
            through::<Post>(),
        ],
    );
    assert_eq!(
        relation.through_parents()[0]
            .qualified_deleted_at_column()
            .as_deref(),
        Some("authors.removed_at")
    );
    assert!(relation.get(&comment(32).await?).await?.is_none());
    let country = relation.get(&comment(33).await?).await?;
    assert_eq!(country.map(|country| country.id), Some(3));
    let trashed = relation.with_trashed(["authors.removed_at"]);
    let country = trashed.get(&comment(32).await?).await?;
    assert_eq!(country.map(|country| country.id), Some(2));
    Ok(())
}

/// An inline foreign key on an aliased model names the column that refers to that model only: the
/// parent's `parent_id` refers to the middle comment, whose default `comment_id` refers to the
/// related comment.
pub async fn inline_foreign_key_on_alias() -> laravel::Result<()> {
    let relation = belongs_to_through::<Comment, Comment>(
        Comment::query,
        through::<Comment>()
            .alias("middle")
            .foreign_key("parent_id"),
    );
    assert_eq!(relation.first_foreign_key_name(), "parent_id");
    let related = relation.get(&comment(34).await?).await?;
    assert_eq!(related.map(|comment| comment.id), Some(31));
    let comments = comments().await?;
    assert_eq!(
        id_of(&relation.eager_load(&comments).await?, |comment| comment.id),
        [None, None, None, Some(31), None]
    );
    Ok(())
}

/// `testGetThroughWithCustomizedLocalKeys`.
pub async fn custom_local_keys() -> laravel::Result<()> {
    let addresses = CustomerAddress::query()
        .order_by(CustomerAddress::id)
        .get()
        .await?;
    let customers = CustomerAddress::vendor_customer()
        .eager_load(&addresses)
        .await?;
    assert_eq!(
        id_of(&customers, |customer| customer.id),
        [Some(41), Some(42), None]
    );
    let third = CustomerAddress::vendor_customer().query(&addresses[2])?;
    assert!(!third.exists().await?);

    let has = CustomerAddress::query()
        .filter(CustomerAddress::vendor_customer().exists()?)
        .order_by(CustomerAddress::id)
        .pluck(CustomerAddress::id)
        .await?;
    assert_eq!(has, [51, 52]);
    Ok(())
}

/// Not in the PHP package: a ULID foreign key and a UUID related key, which laravel-rust binds
/// and stores in lowercase, match their rows lazily, eagerly and in `exists`.
pub async fn uuid_and_ulid_keys() -> laravel::Result<()> {
    let tasks = Task::query().order_by(Task::id).get().await?;
    let teams = Task::team().eager_load(&tasks).await?;
    let teams: Vec<Option<Uuid>> = teams
        .iter()
        .map(|team| team.as_ref().map(|team| team.id))
        .collect();
    assert_eq!(teams, [Some(team_id()), None, None, Some(team_id())]);
    assert_eq!(
        Task::team().get(&tasks[0]).await?.map(|team| team.id),
        Some(team_id())
    );
    assert!(Task::team().get(&tasks[1]).await?.is_none());

    let has = Task::query()
        .filter(Task::team().exists()?)
        .order_by(Task::id)
        .pluck(Task::id)
        .await?;
    assert_eq!(has, [71, 74]);
    let member: String = laravel::db::table("members")
        .order_by("id")
        .value("id")
        .await?
        .unwrap();
    assert_eq!(member, member_ids()[0].to_string());
    assert_eq!(member, member.to_lowercase());
    Ok(())
}

/// The crate only reads: laravel-rust 0.5 repeats a statement whose connection drops, and a
/// repeated read changes nothing.
pub async fn relations_only_read() -> laravel::Result<()> {
    let comments = comments().await?;
    let queries = record_queries();
    Comment::country().get(&comments[0]).await?;
    Comment::country().eager_load(&comments).await?;
    Comment::query()
        .filter(Comment::country().exists()?)
        .filter(!Comment::grandparent().exists()?)
        .get()
        .await?;
    let recorded = take(&queries);
    assert_eq!(recorded.len(), 4, "{recorded:#?}");
    assert!(
        recorded.iter().all(|sql| sql.starts_with("select ")),
        "{recorded:#?}"
    );
    Ok(())
}

const WINE: &str = "Napa Valley wineries";
const RUST: &str = "Rust web framework";
const DIMENSIONS: usize = 8;

/// Not in the PHP fixture: a topic with the embedding of its text.
#[model]
pub struct Topic {
    pub id: i64,
    pub embedding: Vector,
}

#[model]
pub struct Section {
    pub id: i64,
    pub topic_id: i64,
}

#[model]
pub struct Page {
    pub id: i64,
    pub section_id: i64,
}

/// Not in the PHP fixture: a note that replies to another one, with the embedding of its text.
#[model]
pub struct Note {
    pub id: i64,
    pub parent_id: Option<i64>,
    pub embedding: Vector,
}

impl Page {
    fn topic() -> BelongsToThrough<Page, Topic> {
        belongs_to_through(Topic::query, through::<Section>())
    }
}

impl Note {
    /// Its existence query reads a derived table, as the related notes hide the parent's table.
    fn grandparent() -> BelongsToThrough<Note, Note> {
        belongs_to_through(Note::query, through::<Note>().alias("middle"))
            .foreign_key_lookup::<Note>("parent_id")
    }
}

/// The tables with pgvector, and the fake that embeds the texts of the searches. Page 1 is about
/// wine and page 2 about Rust. Note 5's grandparent is about wine and note 6's about Rust.
async fn embedded_texts() -> laravel::Result<ai::EmbeddingsFake> {
    let connection = db::default_connection()?;
    for sql in [
        "create extension if not exists vector",
        "create table topics (id bigint primary key, embedding vector(8) not null)",
        "create table sections (id bigint primary key, topic_id bigint not null)",
        "create table pages (id bigint primary key, section_id bigint not null)",
        "create table notes (id bigint primary key, parent_id bigint, embedding vector(8) not null)",
    ] {
        connection.query(sql).unprepared().await?;
    }
    let embedding = |text: &str| {
        db::vector(Vector::from(
            ai::fake_embedding_for(text, DIMENSIONS).to_vec(),
        ))
    };
    db::table("topics")
        .insert([
            values! { id: 21, embedding: embedding(WINE) },
            values! { id: 22, embedding: embedding(RUST) },
        ])
        .await?;
    db::table("sections")
        .insert([
            values! { id: 11, topic_id: 21 },
            values! { id: 12, topic_id: 22 },
        ])
        .await?;
    db::table("pages")
        .insert([
            values! { id: 1, section_id: 11 },
            values! { id: 2, section_id: 12 },
        ])
        .await?;
    let note = |id: i64, parent: Option<i64>, text: &str| {
        values! { id: id, parent_id: parent, embedding: embedding(text) }
    };
    db::table("notes")
        .insert([
            note(1, None, WINE),
            note(2, None, RUST),
            note(3, Some(1), RUST),
            note(4, Some(2), WINE),
            note(5, Some(3), RUST),
            note(6, Some(4), WINE),
        ])
        .await?;
    Ok(ai::fake_embeddings().reply_with(|request| {
        request
            .texts()
            .into_iter()
            .map(|text| ai::fake_embedding_for(text, DIMENSIONS))
            .collect::<Vec<_>>()
    }))
}

/// laravel-rust 0.5 keeps a text given to `similar_to` or `cosine_distance` out of the SQL and its
/// bindings until the query runs. It must reach the database from every query of a relation, in
/// its place among the other bindings. Only PostgreSQL has vectors here, with pgvector.
pub async fn searches_by_text() -> laravel::Result<()> {
    if db::default_connection()?.driver() != db::Driver::Postgres {
        return Ok(());
    }
    let fake = embedded_texts().await?;
    let pages = Page::query().order_by(Page::id).get().await?;
    let notes = Note::query().order_by(Note::id).get().await?;

    for (text, topics, page, note) in [
        (WINE, [Some(21), None], 1, 5),
        (RUST, [None, Some(22)], 2, 6),
    ] {
        let topic_about = || Topic::embedding.cosine_distance(text).le(0.1);
        let defined =
            Page::topic().constrain(move |query| query.similar_to(Topic::embedding, text, 0.9));
        for (index, expected) in topics.into_iter().enumerate() {
            // Lazy, with the text after the parent's key among the bindings, and before it.
            let found = Page::topic()
                .query(&pages[index])?
                .similar_to(Topic::embedding, text, 0.9)
                .first()
                .await?;
            assert_eq!(found.map(|topic| topic.id), expected, "query: {text}");
            let found = defined.get(&pages[index]).await?;
            assert_eq!(found.map(|topic| topic.id), expected, "get: {text}");
        }
        // Eager, in both of its queries.
        let loaded = Page::topic()
            .eager_load_with(&pages, |query| {
                query.similar_to(Topic::embedding, text, 0.9)
            })
            .await?;
        assert_eq!(id_of(&loaded, |topic| topic.id), topics, "{text}");
        let loaded = defined.eager_load(&pages).await?;
        assert_eq!(id_of(&loaded, |topic| topic.id), topics, "{text}");
        let grandparents = Note::grandparent()
            .eager_load_with(&notes, |query| query.similar_to(Note::embedding, text, 0.9))
            .await?;
        let found: Vec<i64> = notes
            .iter()
            .zip(&grandparents)
            .filter_map(|(note, grandparent)| grandparent.as_ref().map(|_| note.id))
            .collect();
        assert_eq!(found, [note], "{text}");

        // In subqueries of the parent's query, between other bindings.
        for condition in [
            defined.exists()?,
            Page::topic().exists_where(topic_about())?,
        ] {
            let found = Page::query()
                .filter(Page::id.gt(0))
                .filter(condition)
                .filter(Page::id.lt(100))
                .pluck(Page::id)
                .await?;
            assert_eq!(found, [page], "exists: {text}");
        }
        // In a derived table, with another text in the parent's own query.
        let own = if text == WINE { RUST } else { WINE };
        let found = Note::query()
            .filter(Note::embedding.cosine_distance(own).le(0.1))
            .filter(
                Note::grandparent().exists_where(Note::embedding.cosine_distance(text).le(0.1))?,
            )
            .filter(Note::id.lt(100))
            .pluck(Note::id)
            .await?;
        assert_eq!(found, [note], "derived exists: {text}");
    }

    // Building a relation's query or condition embeds nothing. The text is a new one: the
    // framework caches the others' embeddings.
    let unused = "Never searched";
    let about_unused = || Topic::embedding.cosine_distance(unused).le(0.1);
    let _ = Page::topic().exists_where(about_unused())?;
    let _ = Page::topic().query(&pages[0])?.filter(about_unused());
    fake.assert_generated(|request| request.contains(WINE));
    fake.assert_not_generated(|request| request.contains(unused));
    Ok(())
}
