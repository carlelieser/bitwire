//! The integration tests: one test binary for the crate, one module per
//! file (CONTRIBUTING.md, "Tests").

mod ageing_batches;
mod category_migration;
mod challenge_migration;
mod checkpoint_writes;
mod completion_migration;
mod conflict;
mod corrupt_values;
mod counts_agreement;
mod cut;
mod erased;
mod find_agreement;
mod find_cursor;
mod history_plan;
mod ids_chunks;
mod ids_search;
mod kept_options;
mod last_response;
mod log;
mod lossy_paths;
mod plugin_migration;
mod plugins;
mod private_rows;
mod purge;
mod record_fields;
mod recorded_failure;
mod retry_cause;
mod schema_history;
mod scrub_mark;
mod search_agreement;
mod search_index;
mod search_migration;
mod store;
mod support;
mod welcome_migration;
