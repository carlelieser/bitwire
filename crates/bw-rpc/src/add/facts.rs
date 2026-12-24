//! An entry's facts on `job.add` (PLUGINS §7.5, FEATURES F-3.6 "Facts at
//! the add"): what its probe found, held to `job.probe`'s bounds, and kept
//! with its row so a row sent again with other facts is another add.

use bw_app::Facts;
use bw_core::api::add::{AddEntry, AddInput};
use bw_core::api::{ErrorData, ErrorKind, RpcError};
use bw_core::text_bounds::{self, JobText};

/// Why a fact was refused, without it.
const PAST_BOUND: &str = "a fact is past the bound job.probe gives it";

/// The facts of `input`, at `inputs[index]`, or the refusal of the first
/// past its bound: `suggestedName`, `mime`, then `size`.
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

/// The first text fact longer than `job.probe` gives it.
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
