//! The integration tests: one test binary for the crate, one module per
//! file (CONTRIBUTING.md, "Tests").

mod activation;
mod add_window;
mod bundle;
mod call_failure;
mod client_leftovers;
mod clipboard;
#[path = "../stop/clock.rs"]
mod clock;
mod crash_keeping;
mod hidden_start;
mod invalid_settings;
mod job_file;
mod job_inputs;
mod kept_not_newer;
mod kept_update;
mod left_over;
mod link;
mod link_kept;
mod link_pace;
mod link_start;
mod login_item;
mod not_unicode;
mod notify;
mod opened;
mod opened_devices;
mod opened_network;
#[cfg(all(feature = "qa-webdriver", target_os = "macos"))]
mod qa_webdriver;
mod session_calls;
mod session_events;
mod session_faults;
mod set_aside;
mod settings_page;
mod setup_latest;
mod setup_state;
mod setup_unknown;
mod shell_settings;
mod speed_limit;
mod start_failed;
mod support;
mod tray;
mod tray_question;
mod unseen;
mod update;
mod wiring;
