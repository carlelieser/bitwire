//! The integration tests: one test binary for the crate, one module per
//! file (CONTRIBUTING.md, "Tests").

mod api_wire;
mod bandwidth;
mod builtin_categories;
mod categories;
mod category_cases;
mod credential_rules;
mod entry_bounds;
mod event_wire;
mod filename;
mod insecure_hosts;
mod integrity_types;
mod job_category_wire;
mod job_wire;
mod listing;
mod locators_and_ids;
mod plugin;
mod plugin_kv;
mod ports;
mod probe_response;
mod reply_bounds;
mod request_rules;
mod request_view;
mod requests_and_paths;
mod scheduler;
mod secret_origins;
mod segments;
mod sidebar_groups;
mod sidecar;
mod support;
mod text_bounds;
mod transition_properties;
mod transition_table;
