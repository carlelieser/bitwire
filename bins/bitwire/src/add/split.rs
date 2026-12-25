//! Rows grouped into the calls that carry them: at most 10,000 rows and one
//! message (16 MiB) each, so a larger add goes in several (ARCHITECTURE §9.2).

use bw_core::api::MAX_FRAME_LEN;
use bw_core::api::add::MAX_ADD_ROWS;
use serde_json::Value;

use super::send::Rows;

/// What a call holds besides its rows and the options they share.
const ENVELOPE_BYTES: usize = 4_096;

/// `rows` in order, grouped so that each call, with `shared`, fits.
pub fn calls(rows: Rows, shared: &Value) -> Vec<Rows> {
    let budget = MAX_FRAME_LEN.saturating_sub(ENVELOPE_BYTES + shared.to_string().len());
    let mut calls: Vec<Rows> = Vec::new();
    let mut bytes = 0;
    for row in rows {
        let size = row.1.to_string().len() + 1;
        let is_full = calls
            .last()
            .is_none_or(|call| call.len() >= MAX_ADD_ROWS || bytes + size > budget);
        if is_full {
            calls.push(Vec::new());
            bytes = 0;
        }
        bytes += size;
        calls.last_mut().expect("a call").push(row);
    }
    calls
}
