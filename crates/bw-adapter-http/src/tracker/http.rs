//! One announce to an HTTP(S) tracker, following its redirects.

use std::error::Error;

use ::http::{Request, Response, StatusCode, header};
use bytes::Bytes;
use http_body_util::{BodyExt, Empty, Limited};
use hyper::body::Incoming;
use url::Url;

use bw_core::torrent::announce::{
    Announce, AnnounceReply, MAX_REPLY_BYTES, TrackerError, TrackerErrorKind, http,
};

use super::guard::{Unreached, check};
use super::{TrackerClient, unreachable};

/// Redirects followed; a tracker moving to HTTPS needs one.
const MAX_REDIRECTS: usize = 3;
const USER_AGENT: &str = concat!("Bitwire/", env!("CARGO_PKG_VERSION"));

pub(super) async fn announce(
    client: &TrackerClient,
    tracker: &Url,
    announce: &Announce,
) -> Result<AnnounceReply, TrackerError> {
    let mut url = http::announce_url(tracker, announce);
    for _ in 0..=MAX_REDIRECTS {
        check(&url)?;
        let response = send(client, &url).await?;
        if let Some(next) = redirect_target(&url, &response)? {
            url = next;
            continue;
        }
        if response.status() != StatusCode::OK {
            return Err(unreachable(format!("the tracker answered {}", response.status())));
        }
        return http::read_reply(&body(response).await?);
    }
    Err(unreachable("the tracker redirected too many times"))
}

async fn send(client: &TrackerClient, url: &Url) -> Result<Response<Incoming>, TrackerError> {
    let request = Request::get(url.as_str())
        .header(header::USER_AGENT, USER_AGENT)
        .header(header::ACCEPT_ENCODING, "identity")
        .body(Empty::<Bytes>::new())
        .map_err(|_| {
            TrackerError::new(
                TrackerErrorKind::Unsupported,
                "the tracker URL cannot be requested",
            )
        })?;
    client
        .pool
        .request(request)
        .await
        .map_err(|error| transport(&error))
}

/// At most [`MAX_REPLY_BYTES`] of the body; a longer one is malformed.
async fn body(response: Response<Incoming>) -> Result<Bytes, TrackerError> {
    let limited = Limited::new(response.into_body(), MAX_REPLY_BYTES);
    match limited.collect().await {
        Ok(collected) => Ok(collected.to_bytes()),
        Err(error) if error.is::<http_body_util::LengthLimitError>() => Err(TrackerError::new(
            TrackerErrorKind::Malformed,
            "the reply is too large",
        )),
        Err(_) => Err(unreachable("the reply was cut off")),
    }
}

fn transport(error: &(dyn Error + 'static)) -> TrackerError {
    crate::failure::find::<Unreached>(error).map_or_else(
        || unreachable("the tracker could not be reached"),
        TrackerError::from,
    )
}

/// Where a redirect points, when it stays on HTTP(S); a redirect from
/// HTTPS to HTTP is refused, since it would send the info hash, the peer
/// id, and any passkey in the clear.
fn redirect_target(current: &Url, response: &Response<Incoming>) -> Result<Option<Url>, TrackerError> {
    if !response.status().is_redirection() {
        return Ok(None);
    }
    let location = response
        .headers()
        .get(header::LOCATION)
        .and_then(|value| value.to_str().ok());
    let Some(next) = location.and_then(|location| current.join(location).ok()) else {
        return Ok(None);
    };
    if current.scheme() == "https" && next.scheme() == "http" {
        return Err(unreachable("the tracker redirected from HTTPS to HTTP"));
    }
    Ok(matches!(next.scheme(), "http" | "https").then_some(next))
}
