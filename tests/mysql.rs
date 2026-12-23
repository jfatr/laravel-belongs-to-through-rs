//! Every scenario on a real MySQL server. Ignored by default:
//!
//! ```sh
//! BELONGS_TO_THROUGH_TEST_MYSQL_URL=mysql://root:secret@127.0.0.1/belongs_to_through \
//!   cargo test --features database-mysql --test mysql -- --ignored --test-threads=1
//! ```
//!
//! Each test wipes the URL's database and seeds the PHP package's rows.

#![cfg(feature = "database-mysql")]
#![allow(missing_docs)]

mod common;

use common::*;
use laravel::Application;

fn url() -> String {
    std::env::var("BELONGS_TO_THROUGH_TEST_MYSQL_URL")
        .expect("set BELONGS_TO_THROUGH_TEST_MYSQL_URL to run the MySQL tests")
}

fn mysql() -> Application {
    app("mysql", &url())
}

scenario_tests!(
    #[ignore = "needs BELONGS_TO_THROUGH_TEST_MYSQL_URL"]
    app = mysql
);

#[laravel::test(app = common::lost_connection::app)]
#[ignore = "needs BELONGS_TO_THROUGH_TEST_MYSQL_URL"]
async fn relation_queries_survive_a_lost_connection() -> laravel::Result<()> {
    common::lost_connection::relation_queries(&url()).await
}
