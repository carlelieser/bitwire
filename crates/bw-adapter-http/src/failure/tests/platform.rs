//! The refusals of macOS's and Windows's verifiers, built as
//! `rustls-platform-verifier` 0.6.2, the locked version, builds them.

use std::sync::Arc;

use rustls::{CertificateError, OtherError};

use super::*;

/// The verifier's `invalid_certificate` (`verification/mod.rs:67-71`).
fn invalid_certificate(reason: String) -> rustls::Error {
    let reason: Box<dyn Error + Send + Sync> = Box::from(reason);
    rustls::Error::InvalidCertificate(CertificateError::Other(OtherError(Arc::from(reason))))
}

/// What the verifier makes of Apple's `code` (`verification/apple.rs:219-237`),
/// whose description is `description`.
fn apple_refusal(code: i32, description: &str) -> rustls::Error {
    let typed = match code {
        -67602 => CertificateError::NotValidForName,
        -25318 => CertificateError::UnknownIssuer,
        -67820 => CertificateError::Revoked,
        _ => return invalid_certificate(format!("{description}: {code}")),
    };
    rustls::Error::InvalidCertificate(typed)
}

/// What the verifier makes of Windows's chain policy `code`
/// (`verification/windows.rs:645-659`).
fn windows_refusal(code: u32) -> rustls::Error {
    let typed = match code {
        0x800B_010F | 0x800B_0114 => CertificateError::NotValidForName,
        0x8009_2010 => CertificateError::Revoked,
        0x800B_0101 => CertificateError::Expired,
        0x800B_0109 => CertificateError::UnknownIssuer,
        0x800B_0110 => CertificateError::InvalidPurpose,
        _ => {
            let error = std::io::Error::from_raw_os_error(code.cast_signed());
            return invalid_certificate(error.to_string());
        }
    };
    rustls::Error::InvalidCertificate(typed)
}

#[test]
fn apple_s_not_trusted_is_untrusted() {
    let error = apple_refusal(-67843, "“localhost” certificate is not trusted");
    assert_eq!(detail_of(error), Some(FailureDetail::UntrustedCertificate));
}

#[test]
fn apple_s_failure_to_build_a_chain_is_untrusted() {
    let error = apple_refusal(-25318, "no chain");
    assert_eq!(detail_of(error), Some(FailureDetail::UntrustedCertificate));
}

#[test]
fn apple_s_other_refusals_are_not_untrusted() {
    let refusals = [
        (-67602, "“localhost” certificate name does not match input"),
        (-67818, "“localhost” certificate is expired"),
        (-678_430, "an unknown code that starts like not trusted"),
    ];
    for (code, description) in refusals {
        let error = apple_refusal(code, description);
        assert_eq!(detail_of(error.clone()), None, "{error}");
    }
}

#[test]
fn apple_s_revoked_is_withdrawn() {
    let error = apple_refusal(-67820, "“localhost” certificate is revoked");
    assert_eq!(detail_of(error), Some(FailureDetail::RevokedCertificate));
}

#[test]
fn windows_s_revocations_are_withdrawn() {
    for code in [0x8009_2010, 0x800B_010C] {
        let error = windows_refusal(code);
        let detail = detail_of(error.clone());
        assert_eq!(
            detail,
            Some(FailureDetail::RevokedCertificate),
            "{code:#x}: {error}"
        );
    }
}

#[test]
fn windows_s_untrusted_root_is_untrusted() {
    let error = windows_refusal(0x800B_0109);
    assert_eq!(detail_of(error), Some(FailureDetail::UntrustedCertificate));
}

#[test]
fn windows_s_failure_to_build_a_chain_is_untrusted() {
    let error = windows_refusal(0x800B_010A);
    assert_eq!(
        detail_of(error.clone()),
        Some(FailureDetail::UntrustedCertificate),
        "{error}"
    );
}

#[test]
fn windows_s_other_refusals_are_not_untrusted() {
    let refusals = [
        0x800B_010F,
        0x800B_0114,
        0x800B_0101,
        0x800B_0110,
        0x8009_2012,
        0x8009_2013,
    ];
    for code in refusals {
        let error = windows_refusal(code);
        assert_eq!(detail_of(error.clone()), None, "{code:#x}: {error}");
    }
}

/// macOS's own verdict on a self-signed certificate, through the locked
/// verifier itself, so a change to its wording fails here.
#[cfg(target_vendor = "apple")]
#[test]
fn apple_s_verdict_on_a_self_signed_certificate_is_untrusted() {
    use rustls::client::danger::ServerCertVerifier;
    use rustls::pki_types::{ServerName, UnixTime};
    use std::time::Duration;

    let (certificate, _) = super::self_signed(false);
    let verifier = rustls_platform_verifier::Verifier::new(super::handshake::provider()).expect("verifier");
    let name = ServerName::try_from("localhost").expect("name");
    let now = UnixTime::since_unix_epoch(Duration::from_secs(1_767_225_600));

    let error = verifier
        .verify_server_cert(&certificate, &[], &name, &[], now)
        .expect_err("macOS refuses a self-signed certificate");

    let rustls::Error::InvalidCertificate(CertificateError::Other(other)) = &error else {
        panic!("not the unmapped refusal: {error}");
    };
    assert!(other.to_string().ends_with(": -67843"), "{other}");
    assert_eq!(
        detail_of(error.clone()),
        Some(FailureDetail::UntrustedCertificate),
        "{error}"
    );
}
