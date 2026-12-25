//! A throwaway CA and a certificate for `localhost` and `127.0.0.1`, so the
//! server can speak HTTPS and offer HTTP/2 through ALPN; or a self-signed
//! certificate for those names, which no trust store accepts.

use std::sync::Arc;

use rcgen::{
    BasicConstraints, CertificateParams, DnType, ExtendedKeyUsagePurpose, IsCa, Issuer, KeyPair,
    KeyUsagePurpose,
};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use time::{Duration, OffsetDateTime};
use tokio_rustls::TlsAcceptor;

/// What a client must trust, and the acceptor that uses it.
pub(super) struct Tls {
    pub root: CertificateDer<'static>,
    pub acceptor: TlsAcceptor,
}

/// Short validity keeps macOS from refusing the certificate (at most 825 days).
fn valid_for_a_week(params: &mut CertificateParams) {
    let now = OffsetDateTime::now_utc();
    params.not_before = now - Duration::days(1);
    params.not_after = now + Duration::days(7);
}

const NAMES: [&str; 2] = ["localhost", "127.0.0.1"];

/// What a TLS client asked for when it connected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Handshake {
    /// The name it sent (SNI); none when it connected to an address.
    pub server_name: Option<String>,
    /// The protocol ALPN settled on, such as `h2`; none without ALPN.
    pub alpn: Option<String>,
}

impl Handshake {
    pub(super) fn of(connection: &rustls::ServerConnection) -> Self {
        Self {
            server_name: connection.server_name().map(str::to_owned),
            alpn: connection
                .alpn_protocol()
                .map(|protocol| String::from_utf8_lossy(protocol).into_owned()),
        }
    }
}

fn leaf_params(extra: Option<&str>) -> CertificateParams {
    let names: Vec<String> = NAMES.into_iter().chain(extra).map(str::to_owned).collect();
    let mut leaf = CertificateParams::new(names).expect("server params");
    leaf.distinguished_name.push(DnType::CommonName, "localhost");
    leaf.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    valid_for_a_week(&mut leaf);
    leaf
}

pub(super) fn self_signed() -> Tls {
    let key = KeyPair::generate().expect("server key");
    let certificate = leaf_params(None)
        .self_signed(&key)
        .expect("self-signed certificate")
        .der()
        .clone();
    Tls {
        root: certificate.clone(),
        acceptor: acceptor(certificate, &key),
    }
}

pub(super) fn generate() -> Tls {
    generate_for(None)
}

/// A CA and a certificate it signed for `localhost`, `127.0.0.1`, and
/// `extra`.
pub(super) fn generate_for(extra: Option<&str>) -> Tls {
    let ca_key = KeyPair::generate().expect("CA key");
    let mut ca = CertificateParams::new(Vec::<String>::new()).expect("CA params");
    ca.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    ca.distinguished_name.push(DnType::CommonName, "Bitwire test CA");
    ca.key_usages = vec![
        KeyUsagePurpose::KeyCertSign,
        KeyUsagePurpose::CrlSign,
        KeyUsagePurpose::DigitalSignature,
    ];
    valid_for_a_week(&mut ca);
    let root = ca.self_signed(&ca_key).expect("CA certificate").der().clone();
    let issuer = Issuer::new(ca, ca_key);

    let leaf_key = KeyPair::generate().expect("server key");
    let certificate = leaf_params(extra)
        .signed_by(&leaf_key, &issuer)
        .expect("server certificate")
        .der()
        .clone();
    Tls {
        root,
        acceptor: acceptor(certificate, &leaf_key),
    }
}

fn acceptor(certificate: CertificateDer<'static>, key: &KeyPair) -> TlsAcceptor {
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der()));
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let mut config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("TLS versions")
        .with_no_client_auth()
        // Like a real server, without the root: Windows then looks past its own
        // store to the roots the client was given.
        .with_single_cert(vec![certificate], key)
        .expect("server TLS config");
    config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    TlsAcceptor::from(Arc::new(config))
}
