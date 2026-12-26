//! PLUGINS §7.5 "The add dialog".

use bw_core::api::add::{AddInput, AddOptions};
use bw_core::api::plugin_values::{ExtensionValues, ValuesMap, refused_at, stored};
use bw_core::api::{ErrorData, ErrorKind, RpcError};
use bw_core::plugin::PluginValues;

const REFUSED: &str = "a plugin value names no extension or is past its bound";

/// Stage 1: the call's `stepOptions`, after the queue id.
pub(super) fn check_call(options: &AddOptions) -> Result<(), RpcError> {
    refused(
        &options.step_options,
        ValuesMap::StepOptions,
        "options.stepOptions",
    )
}

/// Stage 3: an entry's `answers`, then its `stepOptions`.
pub(super) fn check_entry(index: usize, input: &AddInput) -> Result<(), RpcError> {
    let AddInput::Entry(entry) = input else {
        return Ok(());
    };
    refused(
        &entry.answers,
        ValuesMap::Answers,
        &format!("inputs[{index}].answers"),
    )?;
    refused(
        &entry.step_options,
        ValuesMap::StepOptions,
        &format!("inputs[{index}].stepOptions"),
    )
}

fn refused(values: &ExtensionValues, map: ValuesMap, at: &str) -> Result<(), RpcError> {
    let Some(path) = refused_at(values, map, at) else {
        return Ok(());
    };
    let mut data = ErrorData::of(ErrorKind::InvalidParams);
    data.path = Some(path);
    Err(RpcError::with_data(data, REFUSED))
}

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
