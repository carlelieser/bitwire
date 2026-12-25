use bw_core::api::RefusedRule;
use bw_core::ids::{AdapterId, JobId};
use bw_core::locator::{Handles, Locator, LocatorErrorKind, LocatorRule};
use bw_core::torrent::MagnetErrorKind;
use url::Url;

const INFO_HASH: &str = "c9e15763f722f23e98a29decdfae341b98d53056";

#[test]
fn job_id_round_trips_through_its_string_form() {
    let id = JobId::from_parts(1_700_000_000_000, 42);

    let parsed: JobId = id.to_string().parse().expect("parse own output");

    assert_eq!(parsed, id);
    assert_eq!(id.to_string().len(), 26);
}

#[test]
fn malformed_job_id_is_rejected_with_its_input() {
    let error = "not-a-ulid".parse::<JobId>().unwrap_err();

    assert_eq!(error.input, "not-a-ulid");
}

#[test]
fn ids_sort_by_creation_time() {
    let earlier = JobId::from_parts(1_000, u128::MAX >> 48);
    let later = JobId::from_parts(2_000, 0);

    assert!(earlier < later);
}

#[test]
fn adapter_id_displays_its_name() {
    assert_eq!(AdapterId::new("http").to_string(), "http");
}

#[test]
fn http_input_becomes_a_url_locator() {
    let locator = Locator::parse("  https://example.com/file.iso ").expect("valid URL");

    assert_eq!(
        locator,
        Locator::Url(Url::parse("https://example.com/file.iso").unwrap())
    );
}

#[test]
fn magnet_with_info_hash_becomes_a_magnet_locator() {
    let input = format!("magnet:?xt=urn:btih:{INFO_HASH}&dn=example");

    let locator = Locator::parse(&input).expect("valid magnet");

    let Locator::Magnet(magnet) = locator else {
        panic!("expected a magnet, got {locator:?}")
    };
    assert!(magnet.as_str().contains(INFO_HASH));
}

#[test]
fn magnet_without_info_hash_is_rejected() {
    let error = Locator::parse("magnet:?dn=example").unwrap_err();

    assert_eq!(error.kind, LocatorErrorKind::MagnetWithoutInfoHash);
}

#[test]
fn a_magnet_link_no_torrent_job_takes_is_no_locator() {
    let two_v1 = format!("magnet:?xt=urn:btih:{INFO_HASH}&xt=urn:btih:{}", "ab".repeat(20));
    let short = "magnet:?xt=urn:btih:abc".to_owned();
    let long = format!("magnet:?xt=urn:btih:{INFO_HASH}&dn={}", "a".repeat(64 * 1024));

    let kinds: Vec<_> = [two_v1, short, long]
        .iter()
        .map(|input| Locator::parse(input).unwrap_err().kind)
        .collect();

    assert_eq!(
        kinds,
        [
            LocatorErrorKind::InvalidMagnet(MagnetErrorKind::ConflictingInfoHashes),
            LocatorErrorKind::InvalidMagnet(MagnetErrorKind::InvalidInfoHash),
            LocatorErrorKind::InvalidMagnet(MagnetErrorKind::TooLong),
        ]
    );
}

#[test]
fn relative_input_is_rejected() {
    let error = Locator::parse("downloads/file.iso").unwrap_err();

    assert_eq!(error.kind, LocatorErrorKind::NotAnAbsoluteUrl);
}

#[test]
fn file_url_becomes_a_file_locator() {
    let path = std::env::temp_dir().join("example.torrent");
    let url = Url::from_file_path(&path).expect("absolute temp path");

    let locator = Locator::parse(url.as_str()).expect("valid file URL");

    assert_eq!(locator, Locator::File(path));
}

#[test]
fn file_url_on_another_machine_is_rejected() {
    // Found by the fuzz smoke test: this host made `url` panic on Windows.
    for input in ["file://)tmp{a.orret", "file://server/share/a.torrent"] {
        let error = Locator::parse(input).unwrap_err();

        assert_eq!(error.kind, LocatorErrorKind::NetworkPath, "{input}");
    }
}

#[test]
fn a_drive_letter_path_is_a_local_file_on_every_system() {
    for input in [
        r"C:\a.torrent",
        "c:/a.torrent",
        "C:/dir/x.torrent",
        r"  D:\dir\x.torrent ",
    ] {
        let locator = Locator::parse(input).unwrap_or_else(|error| panic!("{input}: {error}"));

        assert_eq!(locator, Locator::File(input.trim().into()), "{input}");
    }
}

#[test]
fn a_drive_letter_with_nothing_after_it_is_no_url() {
    let error = Locator::parse("C:").unwrap_err();

    assert_eq!(error.kind, LocatorErrorKind::NotAnAbsolutePath);
}

#[test]
fn a_one_letter_scheme_without_a_slash_is_still_a_url() {
    let locator = Locator::parse("x:foo").expect("a URL");

    assert_eq!(locator, Locator::Url(Url::parse("x:foo").unwrap()));
}

#[test]
fn relative_file_path_is_rejected() {
    let error = Locator::from_path(std::path::Path::new("example.torrent")).unwrap_err();

    assert_eq!(error.kind, LocatorErrorKind::NotAnAbsolutePath);
}

#[test]
fn host_match_outranks_scheme_match() {
    assert!(Handles::Host > Handles::Scheme);
    assert!(Handles::Scheme > Handles::No);
}

#[test]
fn a_refused_link_is_never_quoted_with_its_login() {
    for input in [
        "file://ann:s3cret@server/share/a.iso",
        "http://ann:s3cret@[::1/a.iso",
        "magnet://ann:s3cret@host/?dn=a",
    ] {
        let error = Locator::parse(input).expect_err("refused");

        let shown = error.to_string();
        for secret in ["ann", "s3cret"] {
            assert!(!shown.contains(secret), "{input}: {shown}");
        }
    }
}

#[test]
fn a_link_shows_without_its_login() {
    let link = Locator::parse("https://ann:s3cret@example.com/a.iso").expect("a link");

    assert_eq!(link.to_string(), "https://example.com/a.iso");
}

#[test]
fn an_unspecified_address_names_no_host_in_any_form() {
    // The URL parser turns every spelling into `0.0.0.0` or `::` first.
    let named = [
        "http://0.0.0.0/",
        "http://[::]:8080/file",
        "https://[::ffff:0.0.0.0]/",
        "http://0/",
        "http://0x0/",
        "http://0.0/",
        "http://[::0]/",
        "http://[0:0:0:0:0:0:0:0]/",
    ];
    let hosts = [
        "http://127.0.0.1/",
        "http://[::1]/",
        "http://0.0.0.1/",
        "magnet:?xt=urn:btih:00",
    ];

    let unspecified = |inputs: &[&str]| -> Vec<bool> {
        inputs
            .iter()
            .map(|input| Locator::parse(input).is_ok_and(|locator| locator.names_unspecified_address()))
            .collect()
    };

    assert_eq!(unspecified(&named), [true; 8]);
    assert_eq!(unspecified(&hosts), [false, false, false, false]);
}

#[test]
fn a_link_formatted_for_debugging_shows_no_login() {
    let with_login = Locator::parse("https://ann-us3r:pa55-s3cret@example.com/file.bin").expect("a link");
    let with_user = Locator::parse("https://ann-us3r@example.com/file.bin").expect("a link");
    let bare = Locator::parse("https://example.com/file.bin").expect("a link");

    let shown = [&with_login, &with_user, &bare].map(|link| format!("{link:?}"));

    for text in &shown {
        assert!(!text.contains("ann-us3r"), "{text}");
        assert!(!text.contains("pa55-s3cret"), "{text}");
        assert!(text.contains("https://example.com/file.bin"), "{text}");
        assert!(text.contains("password: <redacted>"), "{text}");
    }
    assert!(shown[0].contains("user: Some(<redacted>)"), "{}", shown[0]);
    assert!(shown[1].contains("user: Some(<redacted>)"), "{}", shown[1]);
    assert!(shown[2].contains("user: None"), "{}", shown[2]);
}

#[test]
fn the_unspecified_address_rule_has_its_wire_name() {
    let rule = RefusedRule::from(LocatorRule::UnspecifiedAddress);

    let wire = serde_json::to_value(rule).expect("the rule serializes");

    assert_eq!(wire, serde_json::json!({ "name": "unspecifiedAddress" }));
}
