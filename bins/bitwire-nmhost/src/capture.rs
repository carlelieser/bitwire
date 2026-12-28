//! A capture or a probe as the engine's `job.add` or `job.probe` call: the
//! request options are checked first, against bw-core's own bounds for them,
//! so a capture past a bound never reaches the engine.

use bw_core::request::{RequestContext, Secret};
use bw_core::request_rules::{self, RequestRefusal};
use serde_json::{Value, json};

use crate::protocol::{CaptureBody, CaptureOptions, HostError};

pub fn add_params(body: &CaptureBody) -> Result<Value, HostError> {
    let context = context_of(body.options.as_ref())?;
    request_rules::check(&context).map_err(refused)?;
    Ok(json!({
        "inputs": inputs(body),
        "options": options(body.options.as_ref()),
    }))
}

pub fn probe_params(body: &CaptureBody) -> Result<Value, HostError> {
    let context = context_of(body.options.as_ref())?;
    request_rules::check(&context).map_err(refused)?;
    if body.inputs.len() != 1 {
        return Err(HostError::Invalid(
            "a probe takes one input, as job.probe does".to_owned(),
        ));
    }
    Ok(json!({
        "input": body.inputs[0].input,
        "options": options(body.options.as_ref()),
    }))
}

/// The body's key goes on every input: a capture is one download, and a
/// resend repeats the key so the engine answers it as the same add.
fn inputs(body: &CaptureBody) -> Vec<Value> {
    body.inputs
        .iter()
        .map(|input| {
            let mut entry = json!({ "input": input.input });
            if let Some(name) = &input.name {
                entry["name"] = json!(name);
            }
            if let Some(key) = &body.key {
                entry["key"] = json!(key);
            }
            entry
        })
        .collect()
}

fn options(options: Option<&CaptureOptions>) -> Value {
    let mut fields = serde_json::Map::new();
    let Some(options) = options else {
        return Value::Object(fields);
    };
    if let Some(cookies) = &options.cookies {
        fields.insert("cookies".to_owned(), json!(cookies));
    }
    if !options.headers.is_empty() {
        let headers: Vec<Value> = options
            .headers
            .iter()
            .map(|header| json!({ "name": header.name, "value": header.value }))
            .collect();
        fields.insert("headers".to_owned(), Value::Array(headers));
    }
    if let Some(user_agent) = &options.user_agent {
        fields.insert("userAgent".to_owned(), json!(user_agent));
    }
    if let Some(referrer) = &options.referrer {
        fields.insert("referrer".to_owned(), json!(referrer));
    }
    Value::Object(fields)
}

fn context_of(options: Option<&CaptureOptions>) -> Result<RequestContext, HostError> {
    let mut context = RequestContext::default();
    let Some(options) = options else {
        return Ok(context);
    };
    context.cookies = options
        .cookies
        .as_ref()
        .map(|cookies| Secret::new(cookies.clone()));
    context.headers = options
        .headers
        .iter()
        .map(|header| (header.name.clone(), Secret::new(header.value.clone())))
        .collect();
    context.user_agent = options.user_agent.clone();
    context.referrer = match &options.referrer {
        Some(referrer) => Some(request_rules::referrer(referrer).map_err(refused)?),
        None => None,
    };
    Ok(context)
}

fn refused(refusal: RequestRefusal) -> HostError {
    HostError::Invalid(refusal.to_string())
}
