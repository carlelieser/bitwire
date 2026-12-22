//! A job's request options from the wire: what `job.add` and `job.probe`
//! send with their requests, and what `job.update` changes of them.

use bw_app::{AppError, RequestChange};
use bw_core::api::RpcError;
use bw_core::api::commands::UpdateParams;
use bw_core::api::request::{RequestHeader, RequestParams};
use bw_core::request::{RequestContext, Secret};
use bw_core::request_rules::{self, RequestRefusal};

use crate::jobs::app_error;

/// The request context `params` give; the engine checks the rest of it.
pub fn request_context(params: &RequestParams) -> Result<RequestContext, RequestRefusal> {
    let referrer = params
        .referrer
        .as_ref()
        .map(|referrer| request_rules::referrer(referrer.expose()));
    Ok(RequestContext {
        cookies: params.cookies.clone(),
        headers: header_pairs(&params.headers),
        referrer: referrer.transpose()?,
        user_agent: params.user_agent.clone(),
        ..RequestContext::default()
    })
}

/// What `job.update` changes of the job's request options.
pub fn request_change(params: &UpdateParams) -> Result<RequestChange, RpcError> {
    let referrer = params.referrer.as_ref().map(|referrer| {
        let parsed = referrer
            .as_ref()
            .map(|referrer| request_rules::referrer(referrer.expose()));
        parsed.transpose().map_err(refused)
    });
    Ok(RequestChange {
        headers: params.headers.as_deref().map(header_pairs),
        cookies: params.cookies.clone(),
        user_agent: params.user_agent.clone(),
        referrer: referrer.transpose()?,
    })
}

fn header_pairs(headers: &[RequestHeader]) -> Vec<(String, Secret)> {
    headers
        .iter()
        .map(|header| (header.name.clone(), header.value.clone()))
        .collect()
}

pub fn refused(refusal: RequestRefusal) -> RpcError {
    app_error(AppError::RequestOption(refusal))
}

/// `error`, with a refused option's path placed under `prefix`, where its
/// options object is in the params.
pub fn app_error_within(prefix: &str, error: AppError) -> RpcError {
    match error {
        AppError::RequestOption(refusal) => refused(refusal.within(prefix)),
        other => app_error(other),
    }
}
