//! The integration tests: one test binary for the crate, one module per
//! file (CONTRIBUTING.md, "Tests").

mod cleared_context;
mod client_files;
mod closed_home;
mod conflicts;
mod content_digest;
mod credentials;
mod deadline;
mod engine_marks;
mod environment;
mod exit_code;
mod forget_scan;
mod idle_exit;
mod insecure_hosts;
mod link_logins;
mod lossy_owed_work;
mod non_utf8;
mod owner_only;
mod privacy_scan;
mod private_scan;
mod probe_proxy_text;
mod proxy_unusable;
mod refreshed_origin;
mod request_changes;
mod request_context;
mod settings_file;
mod sidecars;
mod silent_server;
mod speed;
mod speed_held;
mod start_failures;
mod start_lines;
mod support;
mod unbound_origin;
mod walk_first;
mod welcome_upgrade;
