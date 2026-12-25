//! In-memory TLS handshakes through rustls's webpki verifier, the one
//! Linux uses.

use std::sync::Arc;

use rustls::client::WebPkiServerVerifier;
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName};
use rustls::{ClientConfig, ClientConnection, RootCertStore, ServerConfig, ServerConnection};

/// What the server shows the client: its chain, leaf first, and its key.
pub(super) struct Served {
    pub(super) chain: Vec<CertificateDer<'static>>,
    pub(super) key: PrivateKeyDer<'static>,
}

pub(super) fn provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::aws_lc_rs::default_provider())
}

/// A client that trusts `roots` and checks no revocation.
pub(super) fn trusting(roots: RootCertStore) -> ClientConfig {
    ClientConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .expect("versions")
        .with_root_certificates(roots)
        .with_no_client_auth()
}

/// A client that checks certificates with `verifier`.
pub(super) fn verifying(verifier: Arc<WebPkiServerVerifier>) -> ClientConfig {
    ClientConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .expect("versions")
        .with_webpki_verifier(verifier)
        .with_no_client_auth()
}

/// What `client` refuses a handshake with `localhost` for, when the
/// server shows `served`.
pub(super) fn refusal(client: ClientConfig, served: Served) -> rustls::Error {
    let server_config = ServerConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .expect("versions")
        .with_no_client_auth()
        .with_single_cert(served.chain, served.key)
        .expect("server config");
    let name = ServerName::try_from("localhost").expect("name");
    let mut client = ClientConnection::new(Arc::new(client), name).expect("client");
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
