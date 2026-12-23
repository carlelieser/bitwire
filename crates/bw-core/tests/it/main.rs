//! The integration tests: one test binary for the crate, one module per
//! file (CONTRIBUTING.md, "Tests").

mod api_wire;
mod bandwidth;
mod builtin_categories;
mod categories;
mod category_cases;
mod credential_rules;
mod event_wire;
mod filename;
mod insecure_hosts;
mod integrity_types;
mod job_category_wire;
mod job_wire;
mod locators_and_ids;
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
mod torrent_bencode;
mod torrent_info_hash;
mod torrent_layout;
mod torrent_magnet;
mod torrent_metainfo;
mod torrent_metainfo_bytes;
mod torrent_part_store;
mod torrent_piece_set;
mod torrent_selection;
mod transition_properties;
mod transition_table;
