//! A revoked certificate, or one whose revocation the verifier could not
//! tell, is a TLS failure of its own (P-164), not an untrusted one: the
//! issuer is trusted.

use std::sync::Arc;

use rcgen::{
    BasicConstraints, CertificateParams, CertificateRevocationListParams, DnType, IsCa, Issuer, KeyIdMethod,
    KeyPair, KeyUsagePurpose, RevokedCertParams, SerialNumber, date_time_ymd,
};
use rustls::client::WebPkiServerVerifier;
use rustls::pki_types::{CertificateDer, CertificateRevocationListDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::{CertificateError, RootCertStore};

use super::handshake::{self, Served};
use super::*;

const LEAF_SERIAL: u64 = 4242;

struct Authority {
    certificate: CertificateDer<'static>,
    issuer: Issuer<'static, KeyPair>,
}

fn authority(name: &str) -> Authority {
    let key = KeyPair::generate().expect("key");
    let mut params = CertificateParams::new(Vec::new()).expect("params");
    params.distinguished_name.push(DnType::CommonName, name);
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    let certificate = params.self_signed(&key).expect("authority").der().clone();
    Authority {
        certificate,
        issuer: Issuer::new(params, key),
    }
}

/// A certificate for `localhost` that `authority` issued.
fn issued_by(authority: &Authority) -> Served {
    let key = KeyPair::generate().expect("key");
    let mut params = CertificateParams::new(vec!["localhost".to_owned()]).expect("params");
    params.serial_number = Some(SerialNumber::from(LEAF_SERIAL));
    let leaf = params.signed_by(&key, &authority.issuer).expect("leaf");
    Served {
        chain: vec![leaf.der().clone()],
        key: PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der())),
    }
}

/// `authority`'s list, revoking the certificate it issued.
fn revoking_the_leaf(authority: &Authority) -> CertificateRevocationListDer<'static> {
    let revoked = RevokedCertParams {
        serial_number: SerialNumber::from(LEAF_SERIAL),
        revocation_time: date_time_ymd(2025, 1, 1),
        reason_code: None,
        invalidity_date: None,
    };
    let list = CertificateRevocationListParams {
        this_update: date_time_ymd(2025, 1, 1),
        next_update: date_time_ymd(4000, 1, 1),
        crl_number: SerialNumber::from(1),
        issuing_distribution_point: None,
        revoked_certs: vec![revoked],
        key_identifier_method: KeyIdMethod::Sha256,
    };
    list.signed_by(&authority.issuer).expect("list").der().clone()
}

/// What a client that trusts `root` and checks `list` refuses the
/// certificate `root` issued for.
fn refusal(root: &Authority, list: CertificateRevocationListDer<'static>) -> rustls::Error {
    let mut roots = RootCertStore::empty();
    roots.add(root.certificate.clone()).expect("root");
    let verifier = WebPkiServerVerifier::builder_with_provider(Arc::new(roots), handshake::provider())
        .with_crls([list])
        .build()
        .expect("verifier");
    handshake::refusal(handshake::verifying(verifier), issued_by(root))
}

fn failure_of(error: &rustls::Error) -> AdapterFailure {
    let url = Url::parse("https://localhost/").expect("url");
    from_transport(&url, error)
}

#[test]
fn a_revoked_certificate_is_named_withdrawn() {
    let root = authority("trusted root");
    let error = refusal(&root, revoking_the_leaf(&root));

    let failure = failure_of(&error);

    let revoked = rustls::Error::InvalidCertificate(CertificateError::Revoked);
    assert_eq!(error, revoked, "{error}");
    assert_eq!(failure.kind, JobErrorKind::Tls, "{}", failure.message);
    assert_eq!(failure.detail, Some(FailureDetail::RevokedCertificate));
    let reason = "the certificate of localhost was withdrawn by the authority that issued it";
    assert_eq!(failure.message, reason);
}

#[test]
fn a_certificate_of_unknown_revocation_status_is_named_unknown() {
    let root = authority("trusted root");
    let elsewhere = authority("another authority");
    let error = refusal(&root, revoking_the_leaf(&elsewhere));

    let failure = failure_of(&error);

    let unknown = rustls::Error::InvalidCertificate(CertificateError::UnknownRevocationStatus);
    assert_eq!(error, unknown, "{error}");
    assert_eq!(failure.kind, JobErrorKind::Tls, "{}", failure.message);
    assert_eq!(failure.detail, Some(FailureDetail::RevocationUnknown));
    let reason = "bitwire couldn't check whether the certificate of localhost is still valid";
    assert_eq!(failure.message, reason);
}
