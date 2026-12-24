//! `job.add`'s plugin values (PLUGINS §7.5 "The add dialog", A-97): checked
//! against their bounds before anything is added, then kept with each
//! job's request context: its entry's answers and step options, and the
//! call's options for its `batch` steps.

use bw_core::api::add::{AddInput, AddOptions, AddParams};
use bw_core::api::plugin_values::{ValuesMap, refused_at, stored};
use bw_core::api::{ErrorData, ErrorKind, RpcError};
use bw_core::plugin::PluginValues;

/// Why plugin values were refused, without them.
const REFUSED: &str = "a plugin value names no extension or is past its bound";

/// Refuses the first map that breaks a bound or the extension grammar:
/// the call's `options.stepOptions`, then each entry's `answers` and
/// `stepOptions`, in order.
pub(super) fn check(params: &AddParams) -> Result<(), RpcError> {
    let call = refused_at(
        &params.options.step_options,
        ValuesMap::StepOptions,
        "options.stepOptions",
    );
    let entries = || {
        params.inputs.iter().enumerate().find_map(|(index, input)| {
            let AddInput::Entry(entry) = input else {
                return None;
            };
            let answers = format!("inputs[{index}].answers");
            let steps = format!("inputs[{index}].stepOptions");
            refused_at(&entry.answers, ValuesMap::Answers, &answers)
                .or_else(|| refused_at(&entry.step_options, ValuesMap::StepOptions, &steps))
        })
    };
    let Some(path) = call.or_else(entries) else {
        return Ok(());
    };
    let mut data = ErrorData::of(ErrorKind::InvalidParams);
    data.path = Some(path);
    Err(RpcError::with_data(data, REFUSED))
}

/// What the job of `input` keeps for its plugins.
pub(super) fn values(input: &AddInput, options: &AddOptions) -> PluginValues {
    let batch = stored(&options.step_options);
    let AddInput::Entry(entry) = input else {
        return PluginValues {
            answers: Vec::new(),
            step_options: batch,
        };
    };
    PluginValues {
        answers: stored(&entry.answers),
        step_options: stored(&entry.step_options).into_iter().chain(batch).collect(),
    }
}
