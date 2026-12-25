use std::sync::Arc;

use rcgen::{BasicConstraints, CertificateParams, IsCa, KeyPair};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::{OtherError, RootCertStore};

use super::*;
use handshake::Served;

mod handshake;
mod platform;
mod revocation;

fn detail_of(error: rustls::Error) -> Option<FailureDetail> {
    let url = Url::parse("https://localhost/").expect("url");
    from_transport(&url, &error).detail
}

fn refused(certificate: CertificateError) -> Option<FailureDetail> {
    detail_of(rustls::Error::InvalidCertificate(certificate))
}

#[test]
fn a_ca_certificate_used_as_the_server_s_own_is_untrusted() {
    let other = OtherError(Arc::new(webpki::Error::CaUsedAsEndEntity));
    let detail = refused(CertificateError::Other(other));
    assert_eq!(detail, Some(FailureDetail::UntrustedCertificate));
}

#[test]
fn another_webpki_error_is_not_untrusted() {
    let other = OtherError(Arc::new(webpki::Error::EndEntityUsedAsCa));
    assert_eq!(refused(CertificateError::Other(other)), None);
}

#[test]
fn an_expired_certificate_is_not_untrusted() {
    assert_eq!(refused(CertificateError::Expired), None);
}

#[test]
fn a_certificate_for_another_name_is_not_untrusted() {
    assert_eq!(refused(CertificateError::NotValidForName), None);
}

/// A certificate for `localhost` that signs itself, marked CA:TRUE when
/// `is_ca`, as `openssl req -x509` makes it.
fn self_signed(is_ca: bool) -> (CertificateDer<'static>, PrivateKeyDer<'static>) {
    let key = KeyPair::generate().expect("key");
    let mut params = CertificateParams::new(vec!["localhost".to_owned()]).expect("params");
    if is_ca {
        params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    }
    let certificate = params.self_signed(&key).expect("certificate").der().clone();
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der()));
    (certificate, key)
}

/// What a client with no roots refuses a self-signed certificate for.
fn handshake_refusal(is_ca: bool) -> rustls::Error {
    let (certificate, key) = self_signed(is_ca);
    let served = Served {
        chain: vec![certificate],
        key,
    };
    handshake::refusal(handshake::trusting(RootCertStore::empty()), served)
}

#[test]
fn a_self_signed_ca_certificate_is_untrusted_through_webpki() {
    let error = handshake_refusal(true);
    assert_eq!(
        detail_of(error.clone()),
        Some(FailureDetail::UntrustedCertificate),
        "{error}"
    );
}

#[test]
fn a_self_signed_end_entity_certificate_is_untrusted_through_webpki() {
    let error = handshake_refusal(false);
    assert_eq!(
        detail_of(error.clone()),
        Some(FailureDetail::UntrustedCertificate),
        "{error}"
    );
}
