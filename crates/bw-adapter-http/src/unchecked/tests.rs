use rcgen::{CertificateParams, KeyPair};
use rustls::{CertificateError, OtherError};

use super::*;

/// A platform verifier whose verdict is fixed.
#[derive(Debug)]
struct Verdict(Result<(), Error>);

impl ServerCertVerifier for Verdict {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        self.0.clone().map(|()| ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        unreachable!("the insecure path checks signatures itself")
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        unreachable!("the insecure path checks signatures itself")
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        Vec::new()
    }
}

/// What the insecure path makes of a certificate the platform judged so.
fn insecure_verdict(platform: Result<(), Error>) -> Result<(), Error> {
    let key = KeyPair::generate().expect("key");
    let params = CertificateParams::new(vec!["localhost".to_owned()]).expect("params");
    let certificate = params.self_signed(&key).expect("certificate").der().clone();
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let chain = UncheckedChain::new(&provider, Arc::new(Verdict(platform)));
    let name = ServerName::try_from("localhost").expect("name");
    let now = UnixTime::since_unix_epoch(std::time::Duration::from_secs(1_767_225_600));
    chain
        .verify_server_cert(&certificate, &[], &name, &[], now)
        .map(|_| ())
}

fn refused(certificate: CertificateError) -> Result<(), Error> {
    Err(Error::InvalidCertificate(certificate))
}

/// Windows's `CERT_E_REVOKED`, as the platform verifier leaves it
/// (0.6.2, `verification/windows.rs:654-657`).
fn windows_revoked() -> Error {
    let text = std::io::Error::from_raw_os_error(0x800B_010C_u32.cast_signed()).to_string();
    let reason: Box<dyn std::error::Error + Send + Sync> = Box::from(text);
    Error::InvalidCertificate(CertificateError::Other(OtherError(Arc::from(reason))))
}

#[test]
fn a_certificate_the_platform_accepts_is_accepted() {
    assert_eq!(insecure_verdict(Ok(())), Ok(()));
}

#[test]
fn a_revoked_certificate_is_refused() {
    let verdict = insecure_verdict(refused(CertificateError::Revoked));
    assert_eq!(verdict, refused(CertificateError::Revoked));
}

#[test]
fn a_certificate_windows_revoked_is_refused() {
    let verdict = insecure_verdict(Err(windows_revoked()));
    assert!(verdict.is_err(), "{verdict:?}");
}

#[test]
fn any_other_refusal_of_the_platform_is_overridden() {
    let refusals = [
        CertificateError::UnknownIssuer,
        CertificateError::Expired,
        CertificateError::NotValidForName,
        CertificateError::UnknownRevocationStatus,
    ];
    for refusal in refusals {
        let verdict = insecure_verdict(refused(refusal.clone()));
        assert_eq!(verdict, Ok(()), "{refusal:?}");
    }
}

#[test]
fn a_certificate_that_does_not_parse_is_refused_whatever_the_platform_says() {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let chain = UncheckedChain::new(&provider, Arc::new(Verdict(Ok(()))));
    let name = ServerName::try_from("localhost").expect("name");
    let now = UnixTime::since_unix_epoch(std::time::Duration::from_secs(1_767_225_600));
    let garbage = CertificateDer::from(vec![0x30, 0x03, 0x01, 0x01, 0xff]);
    assert!(chain.verify_server_cert(&garbage, &[], &name, &[], now).is_err());
}
