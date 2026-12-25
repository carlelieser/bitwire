//! What the engine sees of a [`GatedProtocol`]: its probes and streams.

use std::sync::Arc;

use async_trait::async_trait;
use bw_core::ids::AdapterId;
use bw_core::locator::{Handles, Locator};
use bw_core::ports::{ByteStream, Probe, ProtocolError, ProtocolPort};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};

use super::super::body;
use super::super::streams::{GatedStream, Tracked};
use super::{GatedProtocol, OCTETS};

#[async_trait]
impl ProtocolPort for GatedProtocol {
    fn id(&self) -> AdapterId {
        AdapterId::new("gated")
    }

    fn handles(&self, locator: &Locator) -> Handles {
        match locator {
            Locator::Url(_) => Handles::Scheme,
            _ => Handles::No,
        }
    }

    async fn probe(
        &self,
        source: &SourceRef,
        _context: &RequestContext,
        options: RequestOptions,
    ) -> Result<Probe, ProtocolError> {
        self.requests.send_modify(|requests| requests.push(options));
        if let Some(failure) = self.probe_failures.lock().expect("lock").pop_front() {
            return Err(failure.into());
        }
        if let Some(form) = self.ask() {
            return Err(ProtocolError::NeedsInput(form));
        }
        let suggested = {
            let suggestions = self.suggestions.lock().expect("lock");
            suggestions.get(&source.locator.to_string()).cloned()
        };
        let (name, media_type) = suggested.unwrap_or_else(|| ("file.bin".to_owned(), OCTETS.to_owned()));
        Ok(Probe {
            size: self.has_size.then(|| body().len() as u64),
            has_ranges: self.has_ranges,
            validator: Some(self.validator.lock().expect("lock").clone()),
            suggested_name: Some(name),
            mime: media_type.parse().ok(),
            response: self.response.lock().expect("lock").clone(),
            ..Probe::default()
        })
    }

    async fn open(&self, request: RangeRequest) -> Result<Box<dyn ByteStream>, ProtocolError> {
        self.requests
            .send_modify(|requests| requests.push(request.options.clone()));
        let (is_first, earlier) = self.record_open(&request);
        let start = request.range.start;
        let is_stalled = is_first && self.stall_first_at == Some(start);
        let delay = match self.slow_first_at {
            Some((offset, delay)) if is_first && offset == start => delay,
            _ => self.chunk_delay,
        };
        if let Some((_, late)) = self.late_opens.filter(|(count, _)| earlier >= *count) {
            tokio::time::sleep(late).await;
        }
        if let Some(failure) = self.failures.lock().expect("lock").pop_front() {
            return Err(failure.into());
        }
        let url = request.source.locator.to_string();
        self.streams.lock().expect("lock").opened(&url);
        let tracked = Tracked {
            streams: Arc::clone(&self.streams),
            url: url.clone(),
        };
        let len = body().len() as u64;
        Ok(Box::new(GatedStream {
            body: body(),
            position: request.range.start,
            end: request.range.end.min(len),
            gate_at: self.gate_at,
            started_at: request.range.start,
            delay,
            is_stalled,
            is_holding_start: self.is_holding_starts,
            is_failing: self.failing_url.as_ref() == Some(&url),
            gate: self.gate.subscribe(),
            tracked,
        }))
    }
}
