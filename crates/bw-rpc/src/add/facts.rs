//! PLUGINS §7.5. Kept with the row, so a row sent again with other facts is another add.

use bw_app::Facts;
use bw_core::api::add::{AddEntry, AddInput};
use bw_core::api::{ErrorData, ErrorKind, RpcError};
use bw_core::text_bounds::{self, JobText};

const PAST_BOUND: &str = "a fact is past the bound job.probe gives it";

pub(super) fn of(index: usize, input: &AddInput) -> Result<Facts, RpcError> {
    let AddInput::Entry(entry) = input else {
        return Ok(Facts::default());
    };
    if let Some(fact) = long_text(entry) {
        return Err(refused(index, fact));
    }
    // `null` reads as `None`, so it stays absent.
    let size = entry.size.as_ref().map(serde_json::Value::as_u64);
    if size.is_some_and(|size| size.is_none()) {
        return Err(refused(index, "size"));
    }
    Ok(Facts {
        mime: entry.mime.clone(),
        size: size.flatten(),
        suggested_name: entry.suggested_name.clone(),
    })
}

fn long_text(entry: &AddEntry) -> Option<&'static str> {
    let texts = [
        ("suggestedName", JobText::Name, &entry.suggested_name),
        ("mime", JobText::Mime, &entry.mime),
    ];
    let past = texts.into_iter().find(|(_, text, value)| {
        value
            .as_deref()
            .is_some_and(|value| text_bounds::check(*text, value).is_err())
    });
    past.map(|(fact, _, _)| fact)
}

fn refused(index: usize, fact: &str) -> RpcError {
    let mut data = ErrorData::of(ErrorKind::InvalidParams);
    data.path = Some(format!("inputs[{index}].{fact}"));
    RpcError::with_data(data, PAST_BOUND)
}
