//! The wire names of failure details, and a detail a newer engine sends.

use bw_core::ports::FailureDetail;

#[test]
fn the_certificate_details_have_their_wire_names() {
    let details = [
        (FailureDetail::RevokedCertificate, "revoked_certificate"),
        (FailureDetail::RevocationUnknown, "revocation_unknown"),
    ];
    for (detail, name) in details {
        assert_eq!(serde_json::to_value(detail).expect("serialises"), name);
        assert_eq!(FailureDetail::from_name(name), Some(detail));
    }
}

#[test]
fn a_detail_this_version_does_not_know_reads_as_unknown() {
    let detail: FailureDetail = serde_json::from_str("\"from_a_newer_engine\"").expect("deserialises");
    assert_eq!(detail, FailureDetail::Unknown);
}

#[test]
fn unknown_is_not_a_name_a_stored_detail_has() {
    assert_eq!(FailureDetail::from_name("unknown"), None);
    assert!(!FailureDetail::ALL.contains(&FailureDetail::Unknown));
}
