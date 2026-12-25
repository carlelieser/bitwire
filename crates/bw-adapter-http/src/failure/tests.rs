use std::sync::Arc;

use rcgen::{BasicConstraints, CertificateParams, IsCa, KeyPair};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName};
use rustls::{ClientConfig, ClientConnection, OtherError, RootCertStore, ServerConfig, ServerConnection};

use super::*;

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

/// What rustls's webpki verifier, the one Linux uses, refuses a handshake
/// with: in memory, with no roots.
fn handshake_refusal(is_ca: bool) -> rustls::Error {
    let (certificate, key) = self_signed(is_ca);
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let client_config = ClientConfig::builder_with_provider(Arc::clone(&provider))
        .with_safe_default_protocol_versions()
        .expect("versions")
        .with_root_certificates(RootCertStore::empty())
        .with_no_client_auth();
    let server_config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("versions")
        .with_no_client_auth()
        .with_single_cert(vec![certificate], key)
        .expect("server config");
    let name = ServerName::try_from("localhost").expect("name");
    let mut client = ClientConnection::new(Arc::new(client_config), name).expect("client");
    let mut server = ServerConnection::new(Arc::new(server_config)).expect("server");
    for _ in 0..10 {
        let mut bytes = Vec::new();
        client.write_tls(&mut bytes).expect("client writes");
        server.read_tls(&mut bytes.as_slice()).expect("server reads");
        server.process_new_packets().expect("server accepts");
        bytes.clear();
        server.write_tls(&mut bytes).expect("server writes");
        client.read_tls(&mut bytes.as_slice()).expect("client reads");
        if let Err(error) = client.process_new_packets() {
            return error;
        }
    }
    panic!("the handshake was not refused");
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
