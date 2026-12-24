//! A job's request options from the wire: what `job.add` and `job.probe`
//! send with their requests, and what `job.update` changes of them.

use bw_app::{AppError, RequestChange};
use bw_core::api::request::{OptionsChange, RequestHeader, RequestParams};
use bw_core::api::{ErrorData, ErrorKind, RpcError};
use bw_core::limit_rules::{LimitField, LimitRefusal};
use bw_core::request::{Credentials, RequestContext, Secret};
use bw_core::request_rules::{self, RequestRefusal};

use crate::errors::{app_error, too_long};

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
        credentials: params.credentials.as_ref().map(Credentials::from),
        ..RequestContext::default()
    })
}

/// What `options` change of a job's request options: the stored ones for
/// `job.update`, the shared ones for a `job.add` entry.
pub fn request_change(options: &OptionsChange) -> Result<RequestChange, RequestRefusal> {
    let referrer = options.referrer.as_ref().map(|referrer| {
        referrer
            .as_ref()
            .map(|referrer| request_rules::referrer(referrer.expose()))
            .transpose()
    });
    Ok(RequestChange {
        headers: options.headers.as_deref().map(header_pairs),
        cookies: options.cookies.clone(),
        user_agent: options.user_agent.clone(),
        referrer: referrer.transpose()?,
        credentials: options
            .credentials
            .as_ref()
            .map(|credentials| credentials.as_ref().map(Credentials::from)),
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

/// A refused job download limit, with `path`, where it is in the params.
pub fn limit_refused(refusal: LimitRefusal, path: String) -> RpcError {
    let mut data = ErrorData::of(ErrorKind::InvalidInput);
    data.field = Some(refusal.field.into());
    data.rule = Some(refusal.rule.into());
    data.path = Some(path);
    RpcError::with_data(data, refusal.to_string())
}

/// `error`, with a refused option's, category's, or download limit's path
/// placed under `prefix`, where its options object is in the params; `""`
/// when the options are the params.
pub fn app_error_within(prefix: &str, error: AppError) -> RpcError {
    match error {
        AppError::RequestOption(refusal) if prefix.is_empty() => refused(refusal),
        AppError::RequestOption(refusal) => refused(refusal.within(prefix)),
        AppError::Category(refusal) if !prefix.is_empty() => {
            app_error(AppError::Category(refusal.within(prefix)))
        }
        AppError::Limit(refusal) if refusal.field == LimitField::DownloadLimit => {
            limit_refused(refusal, within(prefix, "downloadLimit"))
        }
        AppError::TooLong(refusal) => too_long(refusal, &within(prefix, refusal.text.name())),
        other => app_error(other),
    }
}

/// `field`'s path under `prefix`.
pub fn within(prefix: &str, field: &str) -> String {
    if prefix.is_empty() {
        return field.to_owned();
    }
    format!("{prefix}.{field}")
}
