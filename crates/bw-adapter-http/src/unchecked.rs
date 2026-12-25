//! The certificate check for hosts in `tls.insecure_hosts`: the chain and
//! the host name are not checked, but the certificate must parse, must not
//! be one the platform's verifier finds withdrawn (P-164), and the
//! handshake must be signed by its key with an algorithm the provider
//! supports. Protocol versions and cipher suites are those of every other
//! connection.

use std::sync::Arc;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{
    CryptoProvider, WebPkiSupportedAlgorithms, verify_tls12_signature, verify_tls13_signature,
};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::server::ParsedCertificate;
use rustls::{DigitallySignedStruct, Error, SignatureScheme};

use crate::failure;

#[derive(Debug)]
pub(crate) struct UncheckedChain {
    algorithms: WebPkiSupportedAlgorithms,
    platform: Arc<dyn ServerCertVerifier>,
}

impl UncheckedChain {
    /// Checks only the signatures, and asks `platform` only whether the
    /// certificate was withdrawn.
    pub fn new(provider: &Arc<CryptoProvider>, platform: Arc<dyn ServerCertVerifier>) -> Self {
        Self {
            algorithms: provider.signature_verification_algorithms,
            platform,
        }
    }
}

impl ServerCertVerifier for UncheckedChain {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        ParsedCertificate::try_from(end_entity)?;
        match self.platform.verify_server_cert(
            end_entity,
            intermediates,
            server_name,
            ocsp_response,
            now,
        ) {
            Err(error) if failure::is_revoked(&error) => Err(error),
            _ => Ok(ServerCertVerified::assertion()),
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls12_signature(message, cert, dss, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

#[cfg(test)]
mod tests;
