//! Looking for a checksum published next to a URL, while
//! `checksum.sidecar_discovery` is on (FEATURES F-4.1). Each sidecar file is
//! fetched through the protocol adapter as a download's ranges are, so
//! redirects, origin rules, `tls.insecure_hosts`, and the read timeout apply.

use bw_core::ids::{ResourceId, SourceId};
use bw_core::locator::Locator;
use bw_core::ports::{ByteStream, ProtocolPort};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};
use bw_core::sidecar::{Published, SIDECARS, Sidecar, file_name};

use crate::{Engine, fresh};

impl Engine {
    /// The checksum published for `input` in the first sidecar file that
    /// names it; `None` when discovery is off, or no sidecar answers with
    /// one. A sidecar that cannot be fetched or read is no published
    /// checksum, and is not an error.
    pub async fn published_checksum(&self, input: &Locator) -> Option<Published> {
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
        let options = settings.request_options();
        for sidecar in &SIDECARS {
            let Some(sidecar_url) = sidecar.url_for(url) else {
                continue;
            };
            let request = self.sidecar_request(Locator::Url(sidecar_url.clone()), options.clone());
            let text = fetch(&*protocol, request, sidecar).await;
            if let Some(checksum) = text.and_then(|text| sidecar.read(&text, &name)) {
                return Some(Published {
                    checksum,
                    url: sidecar_url,
                });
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

/// The sidecar file's text; `None` when it is missing, longer than the
/// sidecar allows, or not text.
async fn fetch(protocol: &dyn ProtocolPort, request: RangeRequest, sidecar: &Sidecar) -> Option<String> {
    let mut stream: Box<dyn ByteStream> = protocol.open(request).await.ok()?;
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next_chunk().await.ok()? {
        bytes.extend_from_slice(&chunk);
        if bytes.len() as u64 > sidecar.max_bytes {
            return None;
        }
    }
    String::from_utf8(bytes).ok()
}
