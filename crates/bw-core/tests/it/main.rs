//! The integration tests: one test binary for the crate, one module per
//! file (CONTRIBUTING.md, "Tests").

mod api_wire;
mod bandwidth;
mod builtin_categories;
mod categories;
mod category_cases;
mod client;
mod credential_rules;
mod event_wire;
mod filename;
mod insecure_hosts;
mod integrity_types;
mod invisible;
mod invisible_names;
mod job_category_wire;
mod job_wire;
mod locators_and_ids;
mod name_folding;
mod plugin;
mod plugin_kv;
mod ports;
mod probe_response;
mod request_rules;
mod request_view;
mod requests_and_paths;
mod scheduler;
mod secret_origins;
mod segments;
mod sidebar_groups;
mod sidecar;
mod support;
mod text_rule;
mod transition_properties;
mod transition_table;
mod trusted_time_follow_down;
mod trusted_time_step_back;
