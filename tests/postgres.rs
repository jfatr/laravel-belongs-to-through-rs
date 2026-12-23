//! Every scenario on a real PostgreSQL server. Ignored by default:
//!
//! ```sh
//! BELONGS_TO_THROUGH_TEST_POSTGRES_URL=postgres://postgres:secret@127.0.0.1/belongs_to_through \
//!   cargo test --features database-postgres --test postgres -- --ignored --test-threads=1
//! ```
//!
//! Each test wipes the URL's database and seeds the PHP package's rows. The server needs the pgvector
//! extension, for the vector searches.

#![cfg(feature = "database-postgres")]
#![allow(missing_docs)]

mod common;

use common::*;
use laravel::Application;

fn url() -> String {
    std::env::var("BELONGS_TO_THROUGH_TEST_POSTGRES_URL")
        .expect("set BELONGS_TO_THROUGH_TEST_POSTGRES_URL to run the PostgreSQL tests")
}

fn postgres() -> Application {
    app("postgres", &url())
}

scenario_tests!(
    #[ignore = "needs BELONGS_TO_THROUGH_TEST_POSTGRES_URL"]
    app = postgres
);

#[laravel::test(app = common::lost_connection::app)]
#[ignore = "needs BELONGS_TO_THROUGH_TEST_POSTGRES_URL"]
async fn relation_queries_survive_a_lost_connection() -> laravel::Result<()> {
    common::lost_connection::relation_queries(&url()).await
}
