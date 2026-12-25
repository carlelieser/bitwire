//! One source on a test server and one adapter that remembers its sign-ins.

pub mod network;
pub mod proxies;
pub mod trackers;
pub mod udp_tracker;

use std::sync::Arc;

use bw_adapter_http::{CertificateDer, HttpProtocol};
use bw_core::ids::{ResourceId, SourceId};
use bw_core::locator::Locator;
use bw_core::ports::{AdapterFailure, ProtocolError, ProtocolPort};
use bw_core::request::{Credentials, Login, RangeRequest, RequestContext, RequestOptions, Secret, SourceRef};
use bw_runtime::TokioClock;
use bw_testkit::server::{FaultServer, Resource};
use bytes::Bytes;
use url::Url;

pub const BODY: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
pub const PATH: &str = "/files/alphabet.txt";

/// `server` with [`BODY`] at [`PATH`].
pub async fn serving(server: FaultServer) -> FaultServer {
    server.serve(PATH, Resource::new(Bytes::from_static(BODY)));
    server
}

/// [`BODY`] on a plain HTTP server, asked by one adapter.
pub async fn plain() -> Signed {
    Signed::new(serving(FaultServer::start().await).await)
}

pub fn password(user_name: &str, password: &str) -> RequestContext {
    signing_in(Login::Password {
        user_name: Secret::new(user_name),
        password: Secret::new(password),
    })
}

pub fn bearer(token: &str) -> RequestContext {
    signing_in(Login::Bearer(Secret::new(token)))
}

fn signing_in(login: Login) -> RequestContext {
    RequestContext {
        credentials: Some(Credentials {
            login,
            can_send_unencrypted: true,
        }),
        ..RequestContext::default()
    }
}

/// A source at `start` fetched by one adapter, and the server it asks first.
pub struct Signed {
    pub server: FaultServer,
    pub http: HttpProtocol,
    pub source: SourceRef,
}

impl Signed {
    pub fn new(server: FaultServer) -> Self {
        let start = server.url(PATH);
        Self::starting_at(server, start, Vec::new())
    }

    /// Asks `server` first at `start`, trusting `roots` too.
    pub fn starting_at(server: FaultServer, start: Url, roots: Vec<CertificateDer<'static>>) -> Self {
        let http = HttpProtocol::trusting(roots, Arc::new(TokioClock)).expect("client builds");
        let source = SourceRef {
            id: SourceId::from_parts(1, 1),
            resource: ResourceId::from_parts(1, 2),
            locator: Locator::Url(start),
            state: None,
        };
        Self { server, http, source }
    }

    pub async fn probe(&self, context: &RequestContext) {
        let probed = self
            .http
            .probe(&self.source, &self.bound(context), RequestOptions::default())
            .await;
        probed.expect("the probe signs in");
    }

    pub async fn probe_failure(&self, context: &RequestContext) -> AdapterFailure {
        let probed = self
            .http
            .probe(&self.source, &self.bound(context), RequestOptions::default())
            .await;
        failure(probed.expect_err("the probe must fail"))
    }

    /// The whole body, read through one range request.
    pub async fn download(&self, context: &RequestContext) -> Result<Vec<u8>, AdapterFailure> {
        let request = RangeRequest {
            source: self.source.clone(),
            context: self.bound(context),
            options: RequestOptions::default(),
            range: 0..BODY.len() as u64,
            validator: None,
        };
        let mut stream = self.http.open(request).await.map_err(failure)?;
        let mut body = Vec::new();
        while let Some(chunk) = stream.next_chunk().await.map_err(failure)? {
            body.extend_from_slice(&chunk);
        }
        Ok(body)
    }

    /// `context` bound to the link first asked, as the engine binds a job's
    /// to its link.
    pub fn bound(&self, context: &RequestContext) -> RequestContext {
        context.clone().bound_to(&self.source.locator)
    }

    /// The `Authorization` of each request the first server got, in order.
    pub fn authorizations(&self) -> Vec<Option<String>> {
        authorizations(&self.server)
    }
}

pub fn authorizations(server: &FaultServer) -> Vec<Option<String>> {
    let requests = server.requests();
    let sent = requests.iter().map(|request| request.header("authorization"));
    sent.map(|value| value.map(ToOwned::to_owned)).collect()
}

pub fn failure(error: ProtocolError) -> AdapterFailure {
    match error {
        ProtocolError::Failed(failure) => failure,
        ProtocolError::NeedsInput(_) => panic!("http never asks for input"),
    }
}
