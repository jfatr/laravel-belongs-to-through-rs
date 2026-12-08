# Conventions for laravel-belongs-to-through

This crate is a package for [laravel-rust](https://docs.rs/laravel-rust), a port of
[`staudenmeir/belongs-to-through`](https://github.com/staudenmeir/belongs-to-through). It follows the
conventions of Spatie's laravel-rust packages (`spatie-laravel-query-builder`, `spatie-laravel-permission`)
and of the framework itself. Review every change against these rules.

## Rust API

1. Follow the [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/).
2. Every public type implements `Debug` (the `missing_debug_implementations` lint enforces it).
3. Every public item has documentation (`missing_docs`). A public function whose result fails documents
   its failures in an `# Errors` section (`clippy::missing_errors_doc`, part of `clippy::pedantic`).
4. Expected failures return `laravel::Error`, never panic. A panic is acceptable only for a broken
   invariant of this crate, with `unreachable!` and the reason.
5. No `unsafe` (`unsafe_code = "forbid"`).

## laravel-rust

6. Depend on `laravel-rust` with a caret requirement (`version = "0.3"`), never an exact pin (`=0.3.x`):
   an exact pin cannot be combined with applications on a newer patch.
7. Use the framework's public facade (`laravel::…`), never `laravel-rust-database` directly and never a
   `#[doc(hidden)]` item (`__name`), so a 0.3.x release can't break the crate. Today the crate needs none:
   the related query comes from the model's own `query` function, and the parent's foreign key is read
   through `Model::META`.
8. Reuse what the framework owns: the related models are read by the model query (`get`, `first`), so
   its select, connection and eager loads apply; joins, conditions and subqueries go through the query
   builder (`join`, `filter`, `db::exists`, `db::sub`) with bound values. Never build SQL text.

## Behaviour

9. The relation reads the same rows as the PHP package's `BelongsToThrough` for the same path, keys,
   prefix and soft-delete settings. Every difference is in the README's comparison table.
10. The intermediate models run from the related model to the parent, and the default keys follow the
    PHP package: the predecessor's singular table and `_id`, and the predecessor's key.
11. Eager loading binds at most 1000 parent keys per query, as laravel-rust's own eager loads.

## Tests and docs

12. A bug fix comes with a regression test. Integration tests run a real laravel-rust application on
    in-memory SQLite (`tests/common`) with the PHP package's fixture. Each behaviour is a function in
    `tests/common/scenarios.rs`, listed in `scenario_tests!`, so it also runs on PostgreSQL and MySQL
    (`tests/postgres.rs`, `tests/mysql.rs`, ignored without a server).
13. A change to the public API updates the README example and the comparison table with the PHP package.
14. `Cargo.lock` stays committed, including for this library, so CI and advisory checks are reproducible.
15. Nothing is pushed or published without the maintainer's say-so.
16. `scripts/check` must pass: formatting, clippy with `-D warnings`, tests, doctests and docs with
    `-D warnings`.
