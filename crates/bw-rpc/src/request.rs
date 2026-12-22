//! A job's request options from the wire: what `job.add` sends with its
//! requests.

use bw_app::AppError;
use bw_core::api::RpcError;
use bw_core::api::request::{RequestHeader, RequestParams};
use bw_core::request::{RequestContext, Secret};
use bw_core::request_rules::{self, RequestRefusal};

use crate::jobs::app_error;

/// The request context `params` give; the engine checks the rest of it.
pub fn request_context(params: &RequestParams) -> Result<RequestContext, RpcError> {
    let referrer = params.referrer.as_deref().map(request_rules::referrer);
    Ok(RequestContext {
        cookies: params.cookies.clone(),
        headers: header_pairs(&params.headers),
        referrer: referrer.transpose().map_err(refused)?,
        user_agent: params.user_agent.clone(),
        ..RequestContext::default()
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
