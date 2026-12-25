//! The integration tests: one test binary for the crate, one module per
//! file (CONTRIBUTING.md, "Tests").

mod digests;
mod http;
mod http_tracker_limits;
mod http_trackers;
mod insecure_hosts;
mod insecure_redirects;
mod invalid_headers;
mod probe_response;
mod proxies;
mod proxy_blame;
mod proxy_changes;
mod proxy_failures;
mod proxy_tunnels;
mod proxy_unusable;
mod redirect_origins;
mod redirects;
mod referrer_policy;
mod sign_in;
mod sign_in_digest;
mod sign_in_origins;
mod silence;
mod support;
mod tracker_lookups;
mod tracker_rules;
mod transport;
mod udp_trackers;
mod untrusted_certificate;
