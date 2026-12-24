//! Which URLs a pin may download from.

use std::path::Path;

use xtask::vendor::{self, VendorError};

use crate::support::vendor::source;

fn is_allowed(url: &str) -> bool {
    let mut source = source(b"");
    source.url = url.to_owned();
    match vendor::check_upstream(&source) {
        Ok(()) => true,
        Err(VendorError::NotUpstream { .. }) => false,
        Err(other) => panic!("{url}: {other:?}"),
    }
}

#[test]
fn the_repository_pins_the_addendum_sources_at_their_upstreams() {
    let pins = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(vendor::SOURCES);

    let sources = vendor::load(&pins).expect("the pins parse");

    let pinned: Vec<_> = sources
        .iter()
        .map(|source| {
            let name = (source.name.as_str(), source.version.as_str());
            (name, source.sha256.as_str(), source.tree_sha256.as_str())
        })
        .collect();
    assert_eq!(
        pinned,
        [
            (
                ("libtorrent", "2.0.16"),
                "8463b8d786141c3923dbf54ab34e5c3312af9913b591239cb0e30f66ead34b9b",
                "1ea2ff62076201530d018b81056dbcc699b7db78da6d72371862ad489030a715"
            ),
            (
                ("boost", "1.93.0"),
                "cf649f7bb8113fcafbe5741727e70b39101c231247d20155a180de6c8f4ddb1d",
                "91c3aafa797de58c369748a6a5e40d14601bd43e434bdbe929a324a83c12cce4"
            ),
        ]
    );
    for source in &sources {
        assert_eq!(vendor::check_upstream(source), Ok(()), "{}", source.name);
    }
}

#[test]
fn a_release_url_of_each_upstream_is_allowed() {
    for url in [
        "https://github.com/arvidn/libtorrent/releases/download/v2.0.16/libtorrent-rasterbar-2.0.16.tar.gz",
        "https://github.com/boostorg/boost/releases/download/boost-1.93.0/boost-1.93.0-b2-nodocs.tar.gz",
        "https://archives.boost.io/release/1.93.0/source/boost_1_93_0.tar.gz",
    ] {
        assert!(is_allowed(url), "{url}");
    }
}

#[test]
fn a_url_that_could_leave_the_release_path_is_refused() {
    for url in [
        "https://github.com/arvidn/libtorrent/releases/download/../../../evil/x.tar.gz",
        "https://github.com/arvidn/libtorrent/releases/download/v1/..%2f..%2fx.tar.gz",
        "https://github.com/arvidn/libtorrent/releases/download/%2e%2e/x.tar.gz",
        "https://github.com/arvidn/libtorrent/releases/download/./x.tar.gz",
        "https://github.com/arvidn/libtorrent/releases/download//x.tar.gz",
        "https://github.com/arvidn/libtorrent/releases/download/v1\\..\\x.tar.gz",
        "https://github.com/arvidn/libtorrent/releases/download/v1/x.tar.gz?u=1",
        "https://github.com/arvidn/libtorrent/releases/download/v1/x.tar.gz#x",
        "https://github.com/arvidn/libtorrent/releases/download/v1/x[1-2].tar.gz",
        "https://github.com/arvidn/libtorrent/releases/download/v1/x .tar.gz",
    ] {
        assert!(!is_allowed(url), "{url}");
    }
}

#[test]
fn a_url_on_another_host_is_refused() {
    for url in [
        "https://example.org/?https://github.com/arvidn/libtorrent/releases/download/demo.tar.gz",
        "https://user@github.com/arvidn/libtorrent/releases/download/v1/x.tar.gz",
        "https://github.com@example.org/arvidn/libtorrent/releases/download/v1/x.tar.gz",
        "https://github.com:8443/arvidn/libtorrent/releases/download/v1/x.tar.gz",
        "https://github.com.example.org/arvidn/libtorrent/releases/download/v1/x.tar.gz",
        "https://GITHUB.com/arvidn/libtorrent/releases/download/v1/x.tar.gz",
        "http://github.com/arvidn/libtorrent/releases/download/v1/x.tar.gz",
        "https://github.com/arvidn/libtorrent-evil/releases/download/v1/x.tar.gz",
        "https://github.com/someone/libtorrent/releases/download/v1/x.tar.gz",
        "https://archives.boost.io/other/x.tar.gz",
    ] {
        assert!(!is_allowed(url), "{url}");
    }
}
