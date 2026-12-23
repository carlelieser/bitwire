//! Looking for a checksum published next to a URL, while
//! `checksum.sidecar_discovery` is on (FEATURES F-4.1). Each sidecar file is
//! fetched through the protocol adapter as a download's ranges are, so
//! redirects, origin rules, `tls.insecure_hosts`, and the read timeout apply,
//! and it counts against the host's connection caps and quiet period. The
//! whole lookup ends by [`SIDECAR_DEADLINE`], so a probe waits no longer.

use std::time::Duration;

use bw_core::ids::{ResourceId, SourceId};
use bw_core::locator::Locator;
use bw_core::ports::{ByteStream, ProtocolError};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};
use bw_core::sidecar::{Published, SIDECARS, Sidecar, file_name};
use url::Url;

use crate::gateway::Gateway;
use crate::retry::Backoff;
use crate::{Engine, fresh, hosts};

/// How long looking for a published checksum may take, on the engine's
/// clock; past it, nothing is published.
pub const SIDECAR_DEADLINE: Duration = Duration::from_secs(2);

impl Engine {
    /// The checksum published for `input` in the first sidecar file that
    /// names it; `None` when discovery is off, no sidecar answers with one
    /// within [`SIDECAR_DEADLINE`], or the host is quiet. A sidecar that
    /// cannot be fetched or read is no published checksum, and is not an
    /// error.
    pub async fn published_checksum(&self, input: &Locator) -> Option<Published> {
        let clock = &*self.core.shared.jobs.clock;
        tokio::select! {
            published = self.look_up(input) => published,
            () = clock.sleep(SIDECAR_DEADLINE) => None,
        }
    }

    async fn look_up(&self, input: &Locator) -> Option<Published> {
        let shared = &self.core.shared;
        let settings = shared.settings.get();
        let Locator::Url(url) = input else {
            return None;
        };
        if !settings.sidecar_discovery {
            return None;
        }
        let protocol = shared.protocol_for_input(input)?;
        let name = file_name(url)?;
        for sidecar in &SIDECARS {
            let Some(sidecar_url) = sidecar.url_for(url) else {
                continue;
            };
            let locator = Locator::Url(sidecar_url.clone());
            let Some((text, answered_by)) = self.fetch(&protocol, locator, sidecar).await else {
                continue;
            };
            if let Some(checksum) = sidecar.read(&text, &name) {
                let url = answered_by.unwrap_or(sidecar_url);
                return Some(Published { checksum, url });
            }
        }
        None
    }

    fn sidecar_request(&self, locator: Locator, options: RequestOptions) -> RangeRequest {
        let clock = &*self.core.shared.jobs.clock;
        let source = SourceRef {
            id: fresh::id(clock, SourceId::from_parts),
            resource: fresh::id(clock, ResourceId::from_parts),
            locator,
            state: None,
        };
        RangeRequest {
            source,
            context: RequestContext::default(),
            options,
            range: 0..RangeRequest::OPEN_END,
            validator: None,
        }
    }
}

impl Engine {
    /// The text of the sidecar file at `locator`, with the URL that
    /// answered after redirects, fetched over a connection the host's caps
    /// allow; `None` while the host is quiet, or when the file is missing,
    /// longer than the sidecar allows, or not text. A `Retry-After` reply
    /// quiets the host for every job.
    async fn fetch(
        &self,
        protocol: &Gateway,
        locator: Locator,
        sidecar: &Sidecar,
    ) -> Option<(String, Option<Url>)> {
        let shared = &self.core.shared;
        let clock = &*shared.jobs.clock;
        let caps = shared.caps.for_host(hosts::key(&locator).as_deref());
        let is_quiet = || caps.quiet_until(clock.now()).is_some();
        if is_quiet() {
            return None;
        }
        let permit = caps.acquire().await;
        // The host may have gone quiet while this waited for a connection.
        if is_quiet() {
            return None;
        }
        let request = self.sidecar_request(locator, shared.settings.get().request_options());
        let opened = protocol.open(&permit, request).await;
        if let (Err(ProtocolError::Failed(failure)), Some(quiet)) = (&opened, caps.quiet()) {
            let backoff = Backoff::from(&*shared.settings.get());
            quiet.hold_back(failure, clock.now(), &backoff);
        }
        read(opened.ok()?, sidecar).await
    }
}

/// The text of `stream`, with the URL that answered; `None` when it is
/// longer than the sidecar allows, or not text.
async fn read(mut stream: Box<dyn ByteStream>, sidecar: &Sidecar) -> Option<(String, Option<Url>)> {
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next_chunk().await.ok()? {
        bytes.extend_from_slice(&chunk);
        if bytes.len() as u64 > sidecar.max_bytes {
            return None;
        }
    }
    let text = String::from_utf8(bytes).ok()?;
    Some((text, stream.answered_by().cloned()))
}
